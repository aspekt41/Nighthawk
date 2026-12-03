//! The reference air and heat code (M4.3, decision D90): the plain,
//! straightforward version from before the sim was made faster, kept for
//! tests only so the fast code can be checked against it.
//!
//! It works the whole ship's layout out again every second, as the game
//! once did: which tiles connect (`connected_spaces`), the links air and
//! heat move along (`air_links`) and the hull damage round each space.
//! The fast code keeps those instead, and skips what has nothing to do.
//! The equivalence tests below step a map both ways, changing it as a
//! game would, and compare every bit of it every second: any difference
//! fails them.
//!
//! Heat in the solid parts (D96, `map/solid.rs`) moves by the same code
//! both ways, `Map::conduct_heat`: it skips nothing, so has no faster
//! version. The tests run it both ways every few seconds, so they check
//! that the fast code notices the air it warms and cools.
//!
//! Don't change this file to make a test pass. If the rules change on
//! purpose (that would move the golden hash too), change both. D96 did:
//! the air no longer loses heat through the hull each second.

use crate::air::{Mix, vent_ppm, vented_amount};
use crate::heat;
use crate::pos::{Dir, Pos, Vertical};
use crate::space::{Space, Survey};

use super::{Map, root};

impl Map {
    /// [`Map::spread_air`], worked out from scratch.
    pub(crate) fn reference_spread_air(&mut self) -> Vec<usize> {
        let mut venting = Vec::new();
        for space in self.reference_spaces() {
            let hole = self.reference_hole_area(&space);
            if self.reference_settle(&space, hole) > 0 {
                venting.extend_from_slice(&space);
            }
        }
        venting
    }

    /// [`Map::spread_heat`], worked out from scratch.
    pub(crate) fn reference_spread_heat(&mut self) {
        let pressure: Vec<u64> = self.air.iter().map(|mix| mix.total()).collect();
        let links = self.reference_links();
        reference_exchange(&mut self.heat, &pressure, &links);
    }

    /// [`Map::survey`], worked out from scratch.
    pub(crate) fn reference_survey(&self) -> Survey {
        let mut space_of = vec![None; self.air.len()];
        let mut spaces = Vec::new();
        for (number, tiles) in self.reference_spaces().iter().enumerate() {
            for &i in tiles {
                space_of[i] = Some(number);
            }
            let air: u64 = tiles.iter().map(|&i| self.air[i].total()).sum();
            let count = tiles.len() as u64;
            spaces.push(Space {
                tiles: u32::try_from(tiles.len()).unwrap_or(u32::MAX),
                hole_cm2: self.reference_hole_area(tiles),
                pressure_pa: air / count,
            });
        }
        Survey::new((self.width, self.height, self.depth), space_of, spaces)
    }

    fn reference_hole_area(&self, space: &[usize]) -> u64 {
        let mut holes: Vec<usize> = space
            .iter()
            .flat_map(|&i| self.reference_damage_beside(i))
            .collect();
        holes.sort_unstable();
        holes.dedup();
        holes.iter().map(|&h| self.tiles[h].hole_cm2()).sum()
    }

    fn reference_damage_beside(&self, i: usize) -> Vec<usize> {
        let p = self.pos_of(i);
        let sides = [Dir::North, Dir::East, Dir::South, Dir::West].map(|d| p.step(d));
        sides
            .into_iter()
            .filter_map(|q| self.index(q))
            .filter(|&q| self.tiles[q].hole_cm2() > 0)
            .collect()
    }

    fn reference_settle(&mut self, space: &[usize], hole_cm2: u64) -> u64 {
        let before: Vec<u64> = space.iter().map(|&i| self.air[i].total()).collect();
        let mut totals = space.iter().fold([0u64; 3], |sum, &i| {
            let amounts = self.air[i].amounts();
            [
                sum[0] + amounts[0],
                sum[1] + amounts[1],
                sum[2] + amounts[2],
            ]
        });
        let count = space.len() as u64;
        let ppm = vent_ppm(hole_cm2, count);
        let mut escaped = 0;
        for (gas, total) in totals.iter_mut().enumerate() {
            let lost = vented_amount(*total, ppm);
            *total -= lost;
            self.vented[gas] += lost;
            escaped += lost;
        }
        for (k, &i) in space.iter().enumerate() {
            let share = totals.map(|total| total / count + u64::from((k as u64) < total % count));
            self.air[i] = Mix::from_amounts(share);
        }
        let after: Vec<u64> = space.iter().map(|&i| self.air[i].total()).collect();
        self.heat_lost += reference_carry(&mut self.heat, space, &before, &after);
        escaped
    }

    fn reference_spaces(&self) -> Vec<Vec<usize>> {
        let mut parent: Vec<usize> = (0..self.air.len()).collect();
        for (a, b) in self.reference_links() {
            let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
            parent[ra.max(rb)] = ra.min(rb);
        }
        let mut group_of_root: Vec<Option<usize>> = vec![None; self.air.len()];
        let mut spaces: Vec<Vec<usize>> = Vec::new();
        for i in (0..self.air.len()).filter(|&i| self.tiles[i].holds_air()) {
            let r = root(&mut parent, i);
            let group = *group_of_root[r].get_or_insert_with(|| {
                spaces.push(Vec::new());
                spaces.len() - 1
            });
            spaces[group].push(i);
        }
        spaces
    }

    fn reference_links(&self) -> Vec<(usize, usize)> {
        self.positions()
            .flat_map(|p| self.reference_links_from(p))
            .collect()
    }

    fn reference_links_from(&self, p: Pos) -> Vec<(usize, usize)> {
        let Some(from) = self.reference_air_index(p) else {
            return Vec::new();
        };
        let mut targets = vec![Pos::new(p.x + 1, p.y, p.z), Pos::new(p.x, p.y + 1, p.z)];
        if self.get(p).and_then(|t| t.climb) == Some(Vertical::Up) {
            targets.push(p.climb(Vertical::Up));
        }
        targets
            .into_iter()
            .filter_map(|t| Some((from, self.reference_air_index(t)?)))
            .collect()
    }

    fn reference_air_index(&self, p: Pos) -> Option<usize> {
        self.get(p).filter(|tile| tile.holds_air())?;
        self.index(p)
    }
}

/// `heat::carry`, as it was.
fn reference_carry(heat: &mut [u64], space: &[usize], before: &[u64], after: &[u64]) -> u64 {
    let (pool_heat, pool_air) = reference_outflow(heat, space, before, after);
    let vented_air = before.iter().sum::<u64>() - after.iter().sum::<u64>();
    let lost = reference_share(pool_heat, vented_air, pool_air);
    reference_inflow(
        heat,
        space,
        before,
        after,
        (pool_heat - lost, pool_air - vented_air),
    );
    lost
}

fn reference_share(amount: u64, part: u64, whole: u64) -> u64 {
    if whole == 0 {
        return 0;
    }
    let exact = u128::from(amount) * u128::from(part) / u128::from(whole);
    u64::try_from(exact).expect("a share is never more than the amount")
}

fn reference_outflow(
    heat: &mut [u64],
    space: &[usize],
    before: &[u64],
    after: &[u64],
) -> (u64, u64) {
    let mut pool = (0, 0);
    for (k, &i) in space.iter().enumerate() {
        if after[k] < before[k] {
            let left = before[k] - after[k];
            let given = if after[k] == 0 {
                heat[i]
            } else {
                reference_share(heat[i], left, before[k])
            };
            heat[i] -= given;
            pool = (pool.0 + given, pool.1 + left);
        }
    }
    pool
}

fn reference_inflow(
    heat: &mut [u64],
    space: &[usize],
    before: &[u64],
    after: &[u64],
    pool: (u64, u64),
) {
    let (pool_heat, pool_air) = pool;
    let gainers: Vec<(usize, u64)> = space
        .iter()
        .enumerate()
        .filter(|&(k, _)| after[k] > before[k])
        .map(|(k, &i)| (i, after[k] - before[k]))
        .collect();
    let mut handed_out = 0;
    for &(i, gained) in &gainers {
        let given = reference_share(pool_heat, gained, pool_air);
        heat[i] += given;
        handed_out += given;
    }
    let leftover = (pool_heat - handed_out) as usize;
    for &(i, _) in gainers.iter().take(leftover) {
        heat[i] += 1;
    }
}

/// `heat::exchange`, as it was.
fn reference_exchange(heat: &mut [u64], pressure: &[u64], links: &[(usize, usize)]) {
    let flows: Vec<(usize, usize, u64)> = links
        .iter()
        .filter_map(|&(a, b)| reference_flow(heat, pressure, a, b))
        .collect();
    for (from, to, amount) in flows {
        heat[from] -= amount;
        heat[to] += amount;
    }
}

fn reference_flow(
    heat: &[u64],
    pressure: &[u64],
    a: usize,
    b: usize,
) -> Option<(usize, usize, u64)> {
    let (pa, pb) = (pressure[a], pressure[b]);
    let (ta, tb) = (
        heat::temperature(heat[a], pa)?,
        heat::temperature(heat[b], pb)?,
    );
    let (from, to) = if ta >= tb { (a, b) } else { (b, a) };
    let difference = u128::from(ta.abs_diff(tb));
    let capacity = u128::from(pa) * u128::from(pb) / u128::from(pa + pb);
    let amount = difference * capacity * u128::from(heat::MIXING_PER_MILLE) / 1000;
    let amount = u64::try_from(amount).expect("a flow is less than a tile's heat");
    (amount > 0).then_some((from, to, amount))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Tile;

    /// Two decks of 16 × 8: on each, rooms with a door (`+`, shut to
    /// start) between them, joined to the other deck by a ladder, and on
    /// deck 0 a pillar. On deck 1, a sealed room away from the hull, whose
    /// air and heat soon stop moving. Deck 0 is warm, deck 1 cold and thin.
    const DECKS: [[&str; 8]; 2] = [
        [
            "################",
            "#......#.......#",
            "#..#...#.......#",
            "#......+....>..#",
            "#......#.......#",
            "#......#.......#",
            "#......#.......#",
            "################",
        ],
        [
            "################",
            "#######.......##",
            "##....#........#",
            "##....#.....<..#",
            "##....#........#",
            "#######+.......#",
            "#......#.......#",
            "################",
        ],
    ];

    /// Solid heat capacities for the test ships: material 0 is steel,
    /// material 1 aluminium.
    fn capacities() -> Vec<u64> {
        vec![
            heat::solid_capacity(7850, 490),
            heat::solid_capacity(2700, 896),
        ]
    }

    /// How often the tests move heat through the solid parts: more often
    /// than a game does, so a few hundred seconds see plenty of it.
    const CONDUCTION_EVERY: u64 = 7;

    /// The test ship, full of air, with a hot and a cold spot.
    fn ship() -> Map {
        let mut map = Map::filled(16, 8, 2, Tile::WALL);
        map.set_solid_capacities(capacities());
        let glyphs = DECKS.iter().enumerate().flat_map(|(z, rows)| {
            rows.iter().enumerate().flat_map(move |(y, row)| {
                row.chars()
                    .enumerate()
                    .map(move |(x, glyph)| (Pos::new(x as i32, y as i32, z as i32), glyph))
            })
        });
        for (p, glyph) in glyphs {
            let tile = match glyph {
                '.' => Tile::FLOOR,
                '>' => Tile::LADDER_UP,
                '<' => Tile::LADDER_DOWN,
                _ => Tile::WALL,
            };
            map.place(p, 0, tile);
        }
        map.fill_deck_air(0, Mix::STANDARD);
        map.fill_deck_air(1, Mix::from_amounts([10_000, 40_000, 500]));
        map.set_deck_temperature(0, heat::celsius_to_mk(20));
        map.set_deck_temperature(1, heat::celsius_to_mk(-20));
        map.set_temperature(Pos::new(2, 2, 0), heat::celsius_to_mk(90));
        map.set_temperature(Pos::new(10, 5, 1), heat::celsius_to_mk(-90));
        map
    }

    /// What happens in second `t`, before the air and heat move: doors
    /// open and shut, a wall goes up and comes down, a breach opens and
    /// is patched, someone breathes, a machine warms the air, and a tile
    /// is emptied. Everything a game does to a map between seconds.
    fn change(map: &mut Map, t: u64) {
        let toggle = |map: &mut Map, p: Pos| {
            let open = map.get(p).is_some_and(Tile::holds_air);
            map.place(p, 0, if open { Tile::WALL } else { Tile::FLOOR });
        };
        if t % 7 == 3 {
            toggle(map, Pos::new(7, 3, 0));
        }
        if t % 11 == 5 {
            toggle(map, Pos::new(7, 5, 1));
        }
        let events: [(u64, Pos, Tile); 6] = [
            (40, Pos::new(0, 4, 0), Tile::BREACH),
            (70, Pos::new(0, 4, 0), Tile::WALL),
            (90, Pos::new(10, 4, 0), Tile::WALL),
            (130, Pos::new(10, 4, 0), Tile::FLOOR),
            (150, Pos::new(15, 2, 1), Tile::CRACK),
            (160, Pos::new(14, 1, 1), Tile::FLOOR),
        ];
        for &(_, p, tile) in events.iter().filter(|e| e.0 == t) {
            map.place(p, 0, tile);
        }
        map.convert_air(Pos::new(3, 4, 0), 5, false);
        map.convert_air(Pos::new(12, 2, 0), 3, true);
        map.add_heat(Pos::new(5, 5, 0), 300);
        if t == 100 {
            map.set_air(Pos::new(3, 3, 1), Mix::VACUUM);
            // An aluminium wall holds less heat than a steel one.
            map.set_material(Pos::new(7, 1, 0), 1);
        }
    }

    /// Moves heat through the solid parts of both maps, every
    /// [`CONDUCTION_EVERY`] seconds.
    fn conduct(t: u64, maps: [&mut Map; 2]) {
        if t % CONDUCTION_EVERY == CONDUCTION_EVERY - 1 {
            maps.into_iter().for_each(Map::conduct_heat);
        }
    }

    /// Steps the ship `seconds` times both ways, changing it the same
    /// way each second, and checks the two agree on everything, every
    /// second: the map itself (air, heat and every tally), which tiles
    /// vented, and the survey.
    fn check_equivalent(seconds: u64) {
        let mut fast = ship();
        let mut reference = ship();
        // How many seconds the fast code skipped a settled space's air,
        // and a still space's heat: the test must reach both.
        let (mut settled, mut still) = (0, 0);
        for t in 0..seconds {
            if let Some(layout) = &fast.layout.0 {
                settled += u32::from(layout.settled.contains(&true));
                still += u32::from(layout.still.contains(&true));
            }
            change(&mut fast, t);
            change(&mut reference, t);
            assert_eq!(fast.survey(), reference.reference_survey(), "second {t}");
            let vented = fast.spread_air();
            assert_eq!(vented, reference.reference_spread_air(), "second {t}");
            fast.spread_heat();
            reference.reference_spread_heat();
            conduct(t, [&mut fast, &mut reference]);
            assert!(fast == reference, "the maps differ after second {t}");
        }
        assert!(settled > 0 && still > 0, "skipped {settled} and {still}");
    }

    #[test]
    fn the_fast_air_and_heat_match_the_reference_every_second() {
        check_equivalent(240);
    }

    #[test]
    fn the_reference_ship_really_changes() {
        // The equivalence test means something only if the ship does:
        // air vents, heat moves, and rooms join and part.
        let mut map = ship();
        let start = map.clone();
        let mut vented_any = false;
        for t in 0..240 {
            change(&mut map, t);
            vented_any |= !map.reference_spread_air().is_empty();
            map.reference_spread_heat();
            if t.is_multiple_of(CONDUCTION_EVERY) {
                map.conduct_heat();
            }
        }
        assert!(vented_any);
        assert!(map.vented().iter().sum::<u64>() > 0);
        assert!(map.heat_lost() > 0);
        assert_ne!(map.air, start.air);
        assert_ne!(map.solid, start.solid, "heat moved in the walls");
    }

    // --- Random ships ------------------------------------------------------

    /// A tiny random number generator (xorshift64), so the random ships
    /// are the same every run.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }

        /// A number from `low` up to (not including) `high`, as an `i32`.
        fn between(&mut self, low: i32, high: i32) -> i32 {
            low + i32::try_from(self.below(u64::try_from(high - low).unwrap())).unwrap()
        }

        /// A random tile inside the hull of `map`.
        fn inside(&mut self, map: &Map) -> Pos {
            let x = self.between(1, map.width() - 1);
            let y = self.between(1, map.height() - 1);
            Pos::new(x, y, self.between(0, map.depth()))
        }
    }

    /// A random ship: one to three decks of up to 12 × 8, walled round,
    /// with a few walls inside and a ladder between each pair of decks,
    /// full of air, each deck at its own temperature.
    fn random_ship(rng: &mut Rng) -> Map {
        let (w, h, d) = (rng.between(4, 13), rng.between(3, 9), rng.between(1, 4));
        let mut map = Map::filled(w, h, d, Tile::WALL);
        map.set_solid_capacities(capacities());
        let inside: Vec<Pos> = map
            .positions()
            .filter(|p| (1..w - 1).contains(&p.x) && (1..h - 1).contains(&p.y))
            .collect();
        for p in inside {
            let tile = if rng.below(6) == 0 {
                Tile::WALL
            } else {
                Tile::FLOOR
            };
            map.place(p, 0, tile);
        }
        for z in 0..d - 1 {
            // Each pair of decks has its ladder in its own column.
            map.place(Pos::new(1 + z, 1, z), 0, Tile::LADDER_UP);
            map.place(Pos::new(1 + z, 1, z + 1), 0, Tile::LADDER_DOWN);
        }
        for z in 0..d {
            map.fill_deck_air(z, Mix::STANDARD);
            map.set_deck_temperature(z, heat::celsius_to_mk(rng.between(-40, 60)));
        }
        map
    }

    /// One random change, of the kinds a game makes between seconds: a
    /// tile changed (floor, wall, crack, breach), air set (a puff of a few
    /// pascals, which can leave a tile with none, normal air, or vacuum),
    /// gas turned, heat added, a temperature set.
    fn random_change(map: &mut Map, rng: &mut Rng) {
        let p = rng.inside(map);
        let little = |rng: &mut Rng| u32::try_from(rng.below(3)).unwrap();
        match rng.below(10) {
            0 => map.place(p, 0, Tile::FLOOR),
            1 => map.place(p, 0, Tile::WALL),
            2 => map.place(p, 0, Tile::CRACK),
            3 => map.place(p, 0, Tile::BREACH),
            4 => {
                let puff = [little(rng), little(rng), 0].map(u64::from);
                map.set_air(p, Mix::from_amounts(puff));
            }
            5 => map.set_air(p, Mix::STANDARD),
            6 => map.set_air(p, Mix::VACUUM),
            7 => {
                let scrub = rng.below(2) == 0;
                map.convert_air(p, little(rng), scrub);
            }
            8 => {
                map.add_heat(p, rng.below(500));
            }
            _ => map.set_temperature(p, heat::celsius_to_mk(rng.between(-50, 100))),
        }
    }

    /// Steps random ship number `seed` for `seconds` both ways, changing
    /// it at random about one second in four (so there are quiet spells
    /// for air to settle and heat to go still), and checks they agree on
    /// everything every second. Returns how many seconds the fast code
    /// kept a settled or a still space, to show the skips were reached.
    fn check_random_ship(seed: u64, seconds: u64) -> u32 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut fast = random_ship(&mut rng);
        let mut reference = fast.clone();
        let mut skipped = 0;
        for t in 0..seconds {
            if rng.below(4) == 0 {
                // The same change both ways: the same random numbers.
                let mut again = Rng(rng.0);
                random_change(&mut fast, &mut rng);
                random_change(&mut reference, &mut again);
            }
            assert_eq!(
                fast.survey(),
                reference.reference_survey(),
                "ship {seed}, second {t}"
            );
            let vented = fast.spread_air();
            assert_eq!(
                vented,
                reference.reference_spread_air(),
                "ship {seed}, second {t}"
            );
            fast.spread_heat();
            reference.reference_spread_heat();
            conduct(t, [&mut fast, &mut reference]);
            assert!(
                fast == reference,
                "ship {seed}: the maps differ after second {t}"
            );
            assert_eq!(fast.check_kept(), Ok(()), "ship {seed}, second {t}");
            let layout = fast.layout.0.as_ref().expect("kept after a second");
            skipped += u32::from(layout.settled.contains(&true) || layout.still.contains(&true));
        }
        skipped
    }

    #[test]
    fn random_ships_match_the_reference_every_second() {
        let skipped: u32 = (1..=40).map(|seed| check_random_ship(seed, 150)).sum();
        assert!(
            skipped > 1000,
            "the skips were reached only {skipped} times"
        );
    }
}
