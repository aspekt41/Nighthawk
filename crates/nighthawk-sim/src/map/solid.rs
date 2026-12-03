//! The heat in every tile's solid part (D96).
//!
//! Each tile's walls, floor plate and ceiling hold heat too: see "The
//! solid part of every tile" in [`crate::heat`]. This is the map's side of
//! it: how much each tile's solid part holds, what happens to that heat
//! when the tile changes, and the step that moves heat between air and
//! solid parts, along the decks, and out to deep space once a minute.
//!
//! The step is the same plain code for the game and for the tests'
//! reference copy of the air and heat (`map/reference.rs`): nothing in it
//! is skipped or kept between steps, so there's no faster version to
//! check against. All it must do for what the map keeps (D90) is say
//! which spaces' air it warmed or cooled, so they stop being still.

use crate::heat::{self, SPACE_TEMPERATURE_MK};
use crate::pos::Pos;

use super::Map;

impl Map {
    /// Gives the map each material's solid heat capacity (see
    /// [`heat::solid_capacity`]), in the order of the world's list of
    /// materials. Done when a map is built from a file, before its decks
    /// get their temperature, and when a game is loaded; it never changes
    /// afterwards, because content doesn't.
    pub(crate) fn set_solid_capacities(&mut self, capacities: Vec<u64>) {
        self.capacities = capacities;
    }

    /// How much heat tile `i`'s solid part holds per millikelvin: its
    /// material's capacity, or nothing for deep space (an `outside` tile)
    /// or a material the map has no capacity for (maps built in code).
    pub(super) fn solid_capacity_of(&self, i: usize) -> u64 {
        if self.tiles[i].outside {
            return 0;
        }
        let material = usize::from(self.made_of[i]);
        self.capacities.get(material).copied().unwrap_or(0)
    }

    /// The temperature of the solid part of the tile at `p` (its walls,
    /// floor and ceiling) in millikelvin, or `None` if it has none (deep
    /// space) or is off the map.
    pub fn solid_temperature(&self, p: Pos) -> Option<u32> {
        let i = self.index(p)?;
        let mk = self.solid[i].checked_div(self.solid_capacity_of(i))?;
        Some(u32::try_from(mk).expect("a tile temperature fits in u32"))
    }

    /// Sets the temperature of the solid part of the tile at `p`, in
    /// millikelvin, as [`Map::set_temperature`] does its air's. Deep space
    /// has no solid part, so this does nothing there, or off the map.
    pub(crate) fn set_solid_temperature(&mut self, p: Pos, mk: u32) {
        if let Some(i) = self.index(p) {
            self.solid[i] = self.solid_capacity_of(i) * u64::from(mk);
        }
    }

    /// Tile `i`'s solid part held `before` units per millikelvin, and
    /// what the tile is or is made of has just changed: it keeps its
    /// temperature, so it now holds more or less heat. The difference is
    /// booked as heat added or lost, so the ship's heat still adds up. A
    /// tile that had no solid part (deep space) starts at deep space's
    /// temperature.
    pub(super) fn recapacity(&mut self, i: usize, before: u64) {
        let after = self.solid_capacity_of(i);
        if after == before {
            return;
        }
        let mk = match before {
            0 => u64::from(SPACE_TEMPERATURE_MK),
            _ => self.solid[i] / before,
        };
        let (was, now) = (self.solid[i], after * mk);
        self.solid[i] = now;
        // Only one of these is more than nothing.
        self.heat_added += now.saturating_sub(was);
        self.heat_lost += was.saturating_sub(now);
    }

    /// One step of heat moving through the ship's solid parts (D96), for
    /// [`heat::CONDUCTION_SECONDS`] of game time: out to deep space from
    /// every solid part facing it, between neighbouring solid parts on
    /// each deck, and between each tile's air and its own solid part.
    ///
    /// Every flow is worked out from the temperatures at the start of the
    /// step, so the order the tiles are visited in doesn't matter, and
    /// each takes from one store exactly what it gives another. Each is at
    /// most a fraction of what would even out its pair, so a step never
    /// overshoots.
    pub(crate) fn conduct_heat(&mut self) {
        let capacity: Vec<u64> = (0..self.solid.len())
            .map(|i| self.solid_capacity_of(i))
            .collect();
        // Worked out before anything moves (the start of the step).
        let solid_mk: Vec<u64> = self
            .solid
            .iter()
            .zip(&capacity)
            .map(|(&heat, &c)| heat.checked_div(c).unwrap_or(0))
            .collect();
        self.lose_to_space(&capacity);
        self.conduct_between_solids(&capacity, &solid_mk);
        self.conduct_with_air(&capacity, &solid_mk);
    }

    /// Takes each solid part's loss to deep space this step, through each
    /// of its sides that faces it (see [`Map::space_faces`]).
    fn lose_to_space(&mut self, capacity: &[u64]) {
        for (i, &c) in capacity.iter().enumerate() {
            let faces = match c {
                0 => continue,
                _ => self.space_faces(i),
            };
            let lost = heat::space_loss(self.solid[i], c, faces);
            self.solid[i] -= lost;
            self.heat_lost += lost;
        }
    }

    /// How many of tile `i`'s four sides face deep space: past the map's
    /// edge, or an `outside` tile.
    pub(crate) fn space_faces(&self, i: usize) -> u64 {
        let p = self.pos_of(i);
        let sides = [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|(dx, dy)| {
            let q = Pos::new(p.x + dx, p.y + dy, p.z);
            self.get(q).is_none_or(|t| t.outside)
        });
        sides.into_iter().filter(|&faces| faces).count() as u64
    }

    /// Moves heat between each solid part and its east and south
    /// neighbours on the same deck (so each pair is visited once).
    fn conduct_between_solids(&mut self, capacity: &[u64], mk: &[u64]) {
        // `as usize` is safe: the map's size is positive (checked when
        // it's made or loaded).
        let (width, height) = (self.width as usize, self.height as usize);
        for i in (0..capacity.len()).filter(|&i| capacity[i] > 0) {
            let (x, y) = (i % width, i / width % height);
            if x + 1 < width {
                self.conduct_pair(i, i + 1, capacity, mk);
            }
            if y + 1 < height {
                self.conduct_pair(i, i + width, capacity, mk);
            }
        }
    }

    /// Moves heat between the solid parts of tiles `a` and `b`, if both
    /// have one.
    fn conduct_pair(&mut self, a: usize, b: usize, capacity: &[u64], mk: &[u64]) {
        if capacity[b] == 0 {
            return;
        }
        let pair = (capacity[a], capacity[b]);
        let rate = heat::SOLID_TO_SOLID_PER_MILLE;
        if let Some((a_gives, amount)) = heat::step_flow((mk[a], mk[b]), pair, rate) {
            let (from, to) = if a_gives { (a, b) } else { (b, a) };
            self.solid[from] -= amount;
            self.solid[to] += amount;
        }
    }

    /// Moves heat between each tile's air and its solid part. A tile of
    /// air holds `pressure` units of heat per millikelvin (heat is
    /// pressure × temperature). Each space whose air this warms or cools
    /// is no longer still.
    fn conduct_with_air(&mut self, capacity: &[u64], solid_mk: &[u64]) {
        for i in 0..capacity.len() {
            let pressure = self.air[i].total();
            if pressure == 0 || capacity[i] == 0 {
                continue;
            }
            let air_mk = self.heat[i] / pressure;
            let pair = (pressure, capacity[i]);
            let rate = heat::air_to_solid_per_mille(pressure);
            if let Some(flow) = heat::step_flow((air_mk, solid_mk[i]), pair, rate) {
                self.air_to_solid(i, flow);
            }
        }
    }

    /// Moves `amount` of heat between tile `i`'s air and its solid part:
    /// from the air if `air_gives`, else into it. Its space's air is no
    /// longer still.
    fn air_to_solid(&mut self, i: usize, (air_gives, amount): (bool, u64)) {
        // Two mutable references at once are allowed here because they're
        // into different fields of the map. Choosing which gives and which
        // takes, then moving the heat once, keeps it to one subtraction.
        let (air, solid) = (&mut self.heat[i], &mut self.solid[i]);
        let (from, to) = if air_gives {
            (air, solid)
        } else {
            (solid, air)
        };
        *from -= amount;
        *to += amount;
        self.heat_changed(i);
    }

    /// Forgets the heat added and lost, for the level editor: a map being
    /// drawn has no history, so it must be exactly what loading the file
    /// it saves gives (D92), whatever its tiles were before.
    pub(crate) fn forget_heat_history(&mut self) {
        self.heat_added = 0;
        self.heat_lost = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::air::Mix;
    use crate::hash::Fnv64;
    use crate::heat::{CONDUCTION_SECONDS, celsius_to_mk, mk_to_tenths_celsius, solid_capacity};
    use crate::map::Tile;

    /// Material 0 is steel, 1 the hull's nanocarbon alloy, 2 aluminium.
    const STEEL: u16 = 0;
    const HULL: u16 = 1;
    const ALUMINIUM: u16 = 2;

    fn capacities() -> Vec<u64> {
        vec![
            solid_capacity(7850, 490),
            solid_capacity(3200, 710),
            solid_capacity(2700, 896),
        ]
    }

    /// A one-deck ship `w` × `h`: a ring of nanocarbon hull round steel
    /// bulkheads, with each room in `rooms` (`x0`, `y0`, `x1`, `y1`, ends
    /// not included) floored and full of normal air, the whole deck at
    /// `celsius`, air and solid parts alike.
    fn ship(w: i32, h: i32, rooms: &[(i32, i32, i32, i32)], celsius: i32) -> Map {
        let mut map = Map::filled(w, h, 1, Tile::WALL);
        map.set_solid_capacities(capacities());
        let border: Vec<Pos> = map
            .positions()
            .filter(|p| p.x == 0 || p.y == 0 || p.x == w - 1 || p.y == h - 1)
            .collect();
        for p in border {
            map.set_material(p, HULL);
        }
        for &(x0, y0, x1, y1) in rooms {
            for (x, y) in (x0..x1).flat_map(|x| (y0..y1).map(move |y| (x, y))) {
                map.place(Pos::new(x, y, 0), 0, Tile::FLOOR);
            }
        }
        map.fill_deck_air(0, Mix::STANDARD);
        map.set_deck_temperature(0, celsius_to_mk(celsius));
        map
    }

    /// Plays `seconds` on `map` as a game does: air and heat in the air
    /// every second, with `watts` going into the air at `heater`, and the
    /// solid parts once a minute.
    fn run(map: &mut Map, seconds: u64, (heater, watts): (Pos, u64)) {
        for second in 1..=seconds {
            map.spread_air();
            map.spread_heat();
            if second.is_multiple_of(CONDUCTION_SECONDS) {
                map.conduct_heat();
            }
            map.add_heat(heater, watts);
        }
    }

    /// The average air temperature of a room, in tenths of a degree.
    fn room_tenths(map: &Map, (x0, y0, x1, y1): (i32, i32, i32, i32)) -> i32 {
        let tiles: Vec<Pos> = (x0..x1)
            .flat_map(|x| (y0..y1).map(move |y| Pos::new(x, y, 0)))
            .collect();
        let heat: u64 = tiles.iter().map(|&p| map.heat[map.index(p).unwrap()]).sum();
        let air: u64 = tiles.iter().map(|&p| map.air(p).unwrap().total()).sum();
        mk_to_tenths_celsius(heat::temperature(heat, air).unwrap())
    }

    /// The average temperature of a deck's solid parts, in tenths.
    fn solid_tenths(map: &Map) -> i32 {
        let heat: u64 = map.solid.iter().sum();
        let capacity: u64 = (0..map.solid.len()).map(|i| map.solid_capacity_of(i)).sum();
        mk_to_tenths_celsius(heat::temperature(heat, capacity).unwrap())
    }

    fn accounted(map: &Map) -> u64 {
        map.total_heat() + map.heat_lost() - map.heat_added()
    }

    #[test]
    fn thin_air_follows_its_floor_instead_of_reading_hot() {
        // A room at a hundredth of normal pressure, with you in it (100 W
        // of body heat). Before, all of it went into the last wisps of
        // air, which then read hundreds of degrees; now the floor takes
        // nearly all of it, and the thin air soon evens out with it.
        let room = (1, 1, 5, 4);
        let mut map = ship(6, 5, &[room], 20);
        let thin = Mix::STANDARD.scaled(1);
        let tiles: Vec<Pos> = map
            .positions()
            .filter(|&p| map.air(p).is_some_and(|a| a.total() > 0))
            .collect();
        for p in tiles {
            map.set_air(p, thin);
            map.set_temperature(p, celsius_to_mk(20));
        }
        let before = accounted(&map);
        run(&mut map, 10 * CONDUCTION_SECONDS, (Pos::new(2, 2, 0), 100));
        let tenths = room_tenths(&map, room);
        assert!(
            (200..250).contains(&tenths),
            "the air reads {tenths} tenths of a degree"
        );
        assert_eq!(accounted(&map), before, "every joule is still counted");
    }

    #[test]
    fn heat_into_a_tile_shares_out_by_how_full_its_air_is() {
        let mut map = ship(5, 3, &[(1, 1, 4, 2)], 20);
        let p = Pos::new(2, 1, 0);
        let i = map.index(p).unwrap();
        let (air, solid) = (map.heat[i], map.solid[i]);
        assert!(map.add_heat(p, 10));
        let heat = 10 * heat::HEAT_PER_JOULE;
        assert_eq!(map.heat[i] - air, heat, "normal air takes it all");
        assert_eq!(map.solid[i], solid);
        map.set_air(p, Mix::VACUUM);
        assert!(map.add_heat(p, 10), "the floor takes it in vacuum");
        assert_eq!(map.solid[i] - solid, heat);
        let wall = Pos::new(0, 0, 0);
        let w = map.index(wall).unwrap();
        let before = map.solid[w];
        assert!(
            map.add_heat(wall, 10),
            "a wall has no air, only its solid part"
        );
        assert_eq!(map.solid[w] - before, heat);
        assert!(!map.add_heat(Pos::new(9, 9, 0), 10), "off the map");
    }

    #[test]
    fn the_walls_close_more_of_the_gap_the_thinner_the_air() {
        assert_eq!(
            heat::air_to_solid_per_mille(101_325),
            heat::AIR_TO_SOLID_PER_MILLE
        );
        assert_eq!(
            heat::air_to_solid_per_mille(202_650),
            heat::AIR_TO_SOLID_PER_MILLE / 2
        );
        assert_eq!(heat::air_to_solid_per_mille(10_133), 799);
        assert_eq!(
            heat::air_to_solid_per_mille(1_000),
            1000,
            "all of it, at most"
        );
        assert_eq!(heat::air_to_solid_per_mille(0), 1000);
    }

    #[test]
    fn a_heater_warms_a_cold_room_in_minutes_and_its_walls_over_a_day() {
        // A sealed 6 × 6 room at -20 °C, in the middle of a deck of rooms
        // just as cold, with a 300 W heater in a corner (D96's tuning
        // target). Its walls soak up the heat, and pass it on to the
        // rooms around, but the heater wins.
        let corners = [1, 8, 15];
        let rooms: Vec<(i32, i32, i32, i32)> = corners
            .iter()
            .flat_map(|&x| corners.map(|y| (x, y, x + 6, y + 6)))
            .collect();
        let room = rooms[4];
        let mut map = ship(22, 22, &rooms, -20);
        let heater = (Pos::new(8, 8, 0), 300);
        let start = accounted(&map);
        let (mut at, mut done) = (Vec::new(), 0);
        for seconds in [600, 7200, 86_400, 108_000] {
            run(&mut map, seconds - done, heater);
            done = seconds;
            at.push((seconds, room_tenths(&map, room), solid_tenths(&map)));
        }
        let [ten_minutes, two_hours, day, day_and_a_bit] = <[_; 4]>::try_from(at.clone()).unwrap();
        // (seconds, the room's air, the deck's solid parts), in tenths of
        // a degree: the air warms by minutes, the walls by hours.
        assert!(ten_minutes.1 >= -180, "noticeably warmer: {at:?}");
        assert!(two_hours.1 >= -100, "ten degrees warmer: {at:?}");
        assert!(two_hours.2 <= -190, "the deck barely: {at:?}");
        assert!(day.1 > two_hours.1 + 150 && day.2 > two_hours.2, "{at:?}");
        assert!(day_and_a_bit.1 >= 150, "comfortable: {at:?}");
        assert_eq!(accounted(&map), start, "every joule accounted for");
    }

    #[test]
    fn a_dead_deck_drifts_colder_over_weeks_not_hours() {
        // A 64 × 32 deck like the Nighthawk's, in vacuum, at 14 °C: only
        // its hull loses heat, so the cold creeps in from the edges.
        let mut map = ship(64, 32, &[], 14);
        let (start, start_heat) = (solid_tenths(&map), map.total_heat());
        let lost = map.heat_lost();
        for _ in 0..86_400 / CONDUCTION_SECONDS {
            map.conduct_heat();
        }
        let day = solid_tenths(&map);
        // About a degree and a half a day: ten a week.
        assert!((10..=20).contains(&(start - day)), "{start} to {day}");
        assert_eq!(map.total_heat() + map.heat_lost(), start_heat + lost);
    }

    /// The space tile: deep space around a ship that isn't a box.
    const SPACE: Tile = Tile {
        outside: true,
        see_through: true,
        ..Tile::WALL
    };

    #[test]
    fn sides_past_the_edge_or_on_deep_space_face_it() {
        let mut map = ship(5, 4, &[(1, 1, 4, 3)], 20);
        let faces = |map: &Map, x, y| map.space_faces(map.index_of(Pos::new(x, y, 0)).unwrap());
        assert_eq!(faces(&map, 0, 0), 2, "a corner of the hull");
        assert_eq!(faces(&map, 2, 0), 1, "the hull's north side");
        assert_eq!(faces(&map, 2, 1), 0, "a floor inside");
        map.place(Pos::new(2, 0, 0), 0, SPACE);
        assert_eq!(faces(&map, 2, 1), 1, "beside a tile of deep space");
        assert_eq!(faces(&map, 1, 0), 2, "the hull beside it, too");
        // Deep space holds no heat, so none flows into it from its
        // neighbours: only out through their faces.
        let start = accounted(&map);
        map.conduct_heat();
        assert_eq!(map.solid[map.index_of(Pos::new(2, 0, 0)).unwrap()], 0);
        assert_eq!(accounted(&map), start);
    }

    #[test]
    fn walls_and_floors_have_a_temperature_and_deep_space_none() {
        let mut map = ship(5, 4, &[(1, 1, 4, 3)], -5);
        let (wall, floor, off) = (Pos::new(0, 0, 0), Pos::new(2, 1, 0), Pos::new(9, 9, 9));
        assert_eq!(map.solid_temperature(wall), Some(celsius_to_mk(-5)));
        assert_eq!(map.solid_temperature(floor), Some(celsius_to_mk(-5)));
        assert_eq!(map.solid_temperature(off), None);
        map.set_solid_temperature(off, 1); // ignored, no panic
        map.place(wall, 0, SPACE);
        map.set_solid_temperature(wall, celsius_to_mk(20));
        assert_eq!(map.solid_temperature(wall), None, "space has no solid part");
        // A map built in code, with no capacities, has no solid parts.
        let bare = Map::filled(2, 1, 1, Tile::WALL);
        assert_eq!(bare.solid_temperature(Pos::new(0, 0, 0)), None);
    }

    #[test]
    fn a_new_material_keeps_its_temperature_and_the_heat_is_accounted_for() {
        let mut map = ship(5, 4, &[(1, 1, 4, 3)], 20);
        let start = accounted(&map);
        let wall = Pos::new(4, 2, 0);
        // The hull's nanocarbon becomes steel, which holds more heat.
        map.set_material(wall, STEEL);
        assert_eq!(map.solid_temperature(wall), Some(celsius_to_mk(20)));
        assert!(map.heat_added() > 0);
        map.set_material(wall, ALUMINIUM);
        assert_eq!(map.solid_temperature(wall), Some(celsius_to_mk(20)));
        assert!(map.heat_lost() > 0, "aluminium holds less");
        // Cut out into deep space, it takes all its heat with it; put
        // back, it starts as cold as deep space.
        map.place(wall, 0, SPACE);
        assert_eq!(map.solid[map.index_of(wall).unwrap()], 0);
        map.place(wall, 0, Tile::WALL);
        assert_eq!(
            map.solid_temperature(wall),
            Some(heat::SPACE_TEMPERATURE_MK)
        );
        // Floor to wall, the same material: nothing changes.
        let floor = Pos::new(2, 1, 0);
        let before = map.solid.clone();
        map.place(floor, 0, Tile::WALL);
        assert_eq!(map.solid, before);
        assert_eq!(accounted(&map), start, "heat on board + lost - added");
        map.forget_heat_history();
        assert_eq!((map.heat_added(), map.heat_lost()), (0, 0));
    }

    #[test]
    fn a_step_warms_cold_air_from_its_floor_and_its_floor_from_the_walls() {
        let room = (1, 1, 4, 3);
        let mut map = ship(5, 4, &[room], 20);
        let floor = Pos::new(2, 1, 0);
        map.set_temperature(floor, celsius_to_mk(-20));
        map.set_solid_temperature(Pos::new(1, 1, 0), celsius_to_mk(-20));
        map.spread_air();
        map.spread_heat();
        map.spread_heat();
        let still = |map: &mut Map| {
            let layout = map.take_layout();
            map.keep_layout(layout.clone());
            layout.still
        };
        let start = accounted(&map);
        let (air, cold_floor) = (
            map.temperature(floor),
            map.solid_temperature(Pos::new(1, 1, 0)),
        );
        map.conduct_heat();
        assert!(map.temperature(floor) > air, "the floor warms the air");
        assert!(
            map.solid_temperature(Pos::new(1, 1, 0)) > cold_floor,
            "and its neighbours it"
        );
        assert_eq!(still(&mut map), [false], "the room's air must move again");
        assert_eq!(accounted(&map), start);
    }

    #[test]
    fn solid_heat_is_saved_hashed_and_checked() {
        let hash = |m: &Map| {
            let mut h = Fnv64::new();
            m.hash_into(&mut h);
            h.finish()
        };
        let a = ship(5, 4, &[(1, 1, 4, 3)], 20);
        let mut b = a.clone();
        b.set_solid_temperature(Pos::new(0, 0, 0), celsius_to_mk(19));
        assert_ne!(hash(&a), hash(&b));
        let mut shorter = a.clone();
        shorter.solid.pop();
        assert_eq!(
            shorter.check_consistent(),
            Err("map has 20 tiles but solid heat for 19".to_string())
        );
        // Deep space can't hold heat: a save saying it does is damaged.
        let mut warm_space = a.clone();
        warm_space.tiles[0] = SPACE;
        assert_eq!(
            warm_space.check_consistent(),
            Err("tile at Pos { x: 0, y: 0, z: 0 } has solid heat but nothing solid".to_string())
        );
        assert_eq!(a.check_consistent(), Ok(()));
    }
}
