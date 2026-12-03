//! Changing a map in memory: what a level editor does before saving it
//! with [`super::write_map`].
//!
//! Each change keeps the map exactly as loading a file would build it, so
//! saving and loading again gives back the very map that was edited (the
//! tests check this after every kind of change). That means checking what
//! the loader checks (furniture stands on floor, the player starts
//! somewhere they can stand) and keeping lists in the loader's order
//! (furniture and floor items in reading order).

use std::fmt;

use super::{DeckAir, LoadedMap, MAX_PRESSURE_PERCENT};
use crate::air::Mix;
use crate::furniture::Piece;
use crate::heat::{MAX_CELSIUS, MIN_CELSIUS, celsius_to_mk};
use crate::item::{FloorItem, Item, ItemContext};
use crate::pos::Pos;
use crate::wear::CONDITION_FULL;

/// Why a change can't be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// The position isn't on the map.
    OffMap(Pos),
    /// There's no structure, material, kind of cable or furniture with
    /// that number in the map's content.
    NoSuchContent,
    /// Furniture, items and the player need floor to stand on.
    NotFloor(Pos),
    /// Something already stands there that the change would bury.
    InTheWay(Pos),
    /// There's no furniture there that can hold things.
    NoContainer(Pos),
    /// The item doesn't fit in what's already in the furniture.
    TooFull(Pos),
    /// A deck's air outside what a map allows.
    BadAir,
}

/// A position as the map loader's errors say it: "deck 0, row 5,
/// column 12".
fn place(p: &Pos) -> String {
    format!("deck {}, row {}, column {}", p.z, p.y, p.x)
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::OffMap(p) => write!(f, "{} is off the map", place(p)),
            EditError::NoSuchContent => write!(f, "there's no such thing in the content"),
            EditError::NotFloor(p) => write!(f, "{} isn't floor to stand things on", place(p)),
            EditError::InTheWay(p) => write!(f, "something is in the way at {}", place(p)),
            EditError::NoContainer(p) => write!(f, "nothing at {} can hold things", place(p)),
            EditError::TooFull(p) => write!(f, "that doesn't fit in what's at {}", place(p)),
            EditError::BadAir => write!(
                f,
                "a deck's pressure is 0 to {MAX_PRESSURE_PERCENT}% and its temperature \
                 {MIN_CELSIUS} to {MAX_CELSIUS} °C"
            ),
        }
    }
}

impl std::error::Error for EditError {}

/// A position's place in reading order: deck, then row, then column.
fn reading(p: Pos) -> (i32, i32, i32) {
    (p.z, p.y, p.x)
}

impl LoadedMap {
    /// `Ok` if `at` is on the map.
    fn on_map(&self, at: Pos) -> Result<(), EditError> {
        match self.map.in_bounds(at) {
            true => Ok(()),
            false => Err(EditError::OffMap(at)),
        }
    }

    /// `Ok` if someone could stand at `at`: it's on the map and floor.
    fn floor(&self, at: Pos) -> Result<(), EditError> {
        self.on_map(at)?;
        match self.map.get(at).is_some_and(|t| t.is_walkable()) {
            true => Ok(()),
            false => Err(EditError::NotFloor(at)),
        }
    }

    /// The number of the piece of furniture covering `at`, if any.
    pub fn furniture_at(&self, at: Pos) -> Option<usize> {
        let kinds = self.content.furniture();
        self.furniture.iter().position(|piece| {
            piece
                .tiles(&kinds[usize::from(piece.kind)])
                .any(|p| p == at)
        })
    }

    /// Makes the tile at `at` a `structure` (by number) of its own
    /// material, with the air its deck starts with. Making it something
    /// you can't stand on is refused while furniture, items or the player
    /// are there.
    pub fn set_structure(&mut self, at: Pos, structure: u16) -> Result<(), EditError> {
        self.on_map(at)?;
        let made = self.content.structures().get(usize::from(structure));
        let made = made.ok_or(EditError::NoSuchContent)?;
        let tile = made.tile();
        let material = self.content.material_index(&made.material);
        let material = material.ok_or(EditError::NoSuchContent)?;
        let occupied = self.furniture_at(at).is_some()
            || self.floor_items.iter().any(|f| f.at == at)
            || self.player_start == at;
        if !tile.is_walkable() && occupied {
            return Err(EditError::InTheWay(at));
        }
        self.map.place(at, structure, tile);
        self.map.set_material(at, material);
        self.refill_air(at);
        Ok(())
    }

    /// Gives the tile at `at` the air its deck starts with, as loading
    /// does: the deck's mix if it holds air, vacuum if not, and the
    /// deck's temperature either way, in its solid part too (D96).
    /// Changing a tile's material or structure in a game keeps its solid
    /// part's temperature and counts the heat that takes; a map being
    /// drawn has no such history, so that's forgotten.
    fn refill_air(&mut self, at: Pos) {
        let air = self.deck_air(at.z);
        let holds = self.map.get(at).is_some_and(|t| t.holds_air());
        let mix = match holds {
            true => Mix::STANDARD.scaled(air.pressure_percent),
            false => Mix::VACUUM,
        };
        self.map.set_air(at, mix);
        self.map.set_temperature(at, celsius_to_mk(air.celsius));
        self.map
            .set_solid_temperature(at, celsius_to_mk(air.celsius));
        self.map.forget_heat_history();
    }

    /// Deck `z`'s starting air (normal air at 20 °C if the map doesn't
    /// say, as for a map built in code).
    pub fn deck_air(&self, z: i32) -> DeckAir {
        let given = usize::try_from(z).ok().and_then(|z| self.deck_air.get(z));
        given.copied().unwrap_or(DeckAir {
            pressure_percent: 100,
            celsius: super::DEFAULT_CELSIUS,
        })
    }

    /// Changes deck `z`'s starting air, and refills every tile on it.
    pub fn set_deck_air(&mut self, z: i32, air: DeckAir) -> Result<(), EditError> {
        let fits = air.pressure_percent <= MAX_PRESSURE_PERCENT
            && (MIN_CELSIUS..=MAX_CELSIUS).contains(&air.celsius);
        let deck = usize::try_from(z)
            .ok()
            .filter(|_| (0..self.map.depth()).contains(&z));
        let (Some(deck), true) = (deck, fits) else {
            return Err(EditError::BadAir);
        };
        while self.deck_air.len() <= deck {
            let next = self.deck_air(super::to_i32(self.deck_air.len()));
            self.deck_air.push(next);
        }
        self.deck_air[deck] = air;
        let on_deck: Vec<Pos> = self.map.positions().filter(|p| p.z == z).collect();
        for p in on_deck {
            self.refill_air(p);
        }
        Ok(())
    }

    /// Makes the tile at `at` of `material` (by number).
    pub fn set_material(&mut self, at: Pos, material: u16) -> Result<(), EditError> {
        self.on_map(at)?;
        if usize::from(material) >= self.content.materials().len() {
            return Err(EditError::NoSuchContent);
        }
        self.map.set_material(at, material);
        // A different material holds a different amount of heat.
        self.refill_air(at);
        Ok(())
    }

    /// Runs `cable` (by number) through the tile at `at`, or takes the
    /// cable out with `None`.
    pub fn set_cable(&mut self, at: Pos, cable: Option<u16>) -> Result<(), EditError> {
        self.on_map(at)?;
        if cable.is_some_and(|c| usize::from(c) >= self.content.cables().len()) {
            return Err(EditError::NoSuchContent);
        }
        self.map.set_cable(at, cable);
        Ok(())
    }

    /// Stands a new, empty piece of furniture of `kind` (by number) with
    /// its top-left at `at`. Every tile it covers must be free floor, and
    /// the player can't start inside something in the way.
    pub fn add_furniture(&mut self, kind: u16, at: Pos, turned: bool) -> Result<(), EditError> {
        let made = self.content.furniture().get(usize::from(kind));
        let made = made.ok_or(EditError::NoSuchContent)?;
        let material = self.content.material_index(&made.material);
        let piece = Piece {
            kind,
            material: material.ok_or(EditError::NoSuchContent)?,
            at,
            turned,
            contents: Vec::new(),
            stored_j: 0,
            condition: CONDITION_FULL,
        };
        // The player's start is drawn `@`, so it can only be under a
        // piece one tile big, and one you can stand in.
        let one_tile = made.footprint(turned) == (1, 1);
        for p in piece.tiles(made) {
            self.floor(p)?;
            let buries_start = p == self.player_start && !(made.walkable && one_tile);
            if self.furniture_at(p).is_some() || buries_start {
                return Err(EditError::InTheWay(p));
            }
        }
        let after = self
            .furniture
            .iter()
            .filter(|f| reading(f.at) < reading(at));
        let place = after.count();
        self.furniture.insert(place, piece);
        Ok(())
    }

    /// Takes away the piece of furniture covering `at`, with what's in it.
    pub fn remove_furniture(&mut self, at: Pos) -> Option<Piece> {
        let n = self.furniture_at(at)?;
        Some(self.furniture.remove(n))
    }

    /// Lays `item` on the floor at `at`, on top of anything there.
    pub fn put_item(&mut self, at: Pos, item: Item) -> Result<(), EditError> {
        self.floor(at)?;
        let before = self
            .floor_items
            .iter()
            .filter(|f| reading(f.at) <= reading(at));
        let place = before.count();
        self.floor_items.insert(place, FloorItem { at, item });
        Ok(())
    }

    /// Takes every item off the floor at `at`.
    pub fn take_items(&mut self, at: Pos) -> Vec<Item> {
        let (here, rest) = std::mem::take(&mut self.floor_items)
            .into_iter()
            .partition(|f| f.at == at);
        self.floor_items = rest;
        here.into_iter().map(|f| f.item).collect()
    }

    /// Puts `item` in the furniture covering `at`, if it holds things and
    /// there's room.
    pub fn put_in_furniture(&mut self, at: Pos, item: Item) -> Result<(), EditError> {
        let n = self.furniture_at(at).ok_or(EditError::NoContainer(at))?;
        let kind = &self.content.furniture()[usize::from(self.furniture[n].kind)];
        if kind.holds_ml == 0 {
            return Err(EditError::NoContainer(at));
        }
        let ctx = ItemContext {
            types: self.content.item_types(),
            materials: self.content.materials(),
        };
        let inside: u64 = self.furniture[n]
            .contents
            .iter()
            .map(|i| ctx.volume_ml(i))
            .sum();
        if inside + ctx.volume_ml(&item) > u64::from(kind.holds_ml) {
            return Err(EditError::TooFull(at));
        }
        self.furniture[n].contents.push(item);
        Ok(())
    }

    /// Moves where the player starts to `at`: floor, and not inside
    /// furniture, unless it's one tile big and you can stand in it (the
    /// start is drawn `@`, which can't be part of a bigger piece).
    pub fn move_start(&mut self, at: Pos) -> Result<(), EditError> {
        self.floor(at)?;
        let kinds = self.content.furniture();
        let piece = self.furniture_at(at).map(|n| &self.furniture[n]);
        let blocked = piece.map(|p| (&kinds[usize::from(p.kind)], p.turned));
        if blocked.is_some_and(|(k, turned)| !k.walkable || k.footprint(turned) != (1, 1)) {
            return Err(EditError::InTheWay(at));
        }
        self.player_start = at;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use crate::map_file::write_map;

    /// A 6 × 4 room with the player at (1, 1), one deck.
    fn room() -> LoadedMap {
        let json = serde_json::json!({
            "id": "room", "name": "Room", "legend": { "#": "wall", ".": "floor" },
            "decks": [ { "rows": [ "######", "#@...#", "#....#", "######" ] } ],
        });
        parse_map(&json.to_string()).unwrap()
    }

    fn s(map: &LoadedMap, id: &str) -> u16 {
        map.content.structure_index(id).unwrap()
    }

    fn f(map: &LoadedMap, id: &str) -> u16 {
        map.content.furniture_index(id).unwrap()
    }

    fn item(map: &LoadedMap, id: &str) -> Item {
        let kind = map.content.item_type_index(id).unwrap();
        Item::new(kind, 0, map.content.item_types())
    }

    /// `map` saved and loaded again is `map`.
    fn survives_saving(map: &LoadedMap) {
        let text = write_map(map).unwrap();
        assert_eq!(&parse_map(&text).unwrap(), map, "{text}");
    }

    #[test]
    fn a_new_wall_or_floor_gets_its_material_and_its_decks_air() {
        let mut map = room();
        let wall = Pos::new(4, 2, 0);
        map.set_structure(wall, s(&map, "wall")).unwrap();
        assert_eq!(map.map.air(wall), Some(Mix::VACUUM));
        let floor = Pos::new(0, 1, 0);
        map.set_structure(floor, s(&map, "floor")).unwrap();
        assert_eq!(map.map.air(floor), Some(Mix::STANDARD));
        map.set_material(floor, 1).unwrap();
        map.set_cable(floor, Some(0)).unwrap();
        survives_saving(&map);
        map.set_cable(floor, None).unwrap();
        assert_eq!(map.map.cable_at(floor), None);
    }

    #[test]
    fn changes_off_the_map_or_to_unknown_content_are_refused() {
        let mut map = room();
        let off = Pos::new(9, 9, 0);
        let here = Pos::new(2, 2, 0);
        assert_eq!(map.set_structure(off, 0), Err(EditError::OffMap(off)));
        assert_eq!(map.set_structure(here, 999), Err(EditError::NoSuchContent));
        assert_eq!(map.set_material(off, 0), Err(EditError::OffMap(off)));
        assert_eq!(map.set_material(here, 999), Err(EditError::NoSuchContent));
        assert_eq!(map.set_cable(off, None), Err(EditError::OffMap(off)));
        assert_eq!(
            map.set_cable(here, Some(999)),
            Err(EditError::NoSuchContent)
        );
        assert_eq!(
            map.add_furniture(999, here, false),
            Err(EditError::NoSuchContent)
        );
        assert_eq!(map, room(), "refused changes change nothing");
    }

    #[test]
    fn walling_over_furniture_items_or_the_start_is_refused() {
        let mut map = room();
        let wall = s(&map, "wall");
        let start = map.player_start;
        assert_eq!(
            map.set_structure(start, wall),
            Err(EditError::InTheWay(start))
        );
        let here = Pos::new(3, 1, 0);
        map.put_item(here, item(&map, "scrap")).unwrap();
        assert_eq!(
            map.set_structure(here, wall),
            Err(EditError::InTheWay(here))
        );
        let there = Pos::new(4, 2, 0);
        map.add_furniture(f(&map, "crate"), there, false).unwrap();
        assert_eq!(
            map.set_structure(there, wall),
            Err(EditError::InTheWay(there))
        );
        map.set_structure(there, s(&map, "floor")).unwrap();
    }

    #[test]
    fn furniture_stands_on_free_floor_in_reading_order() {
        let mut map = room();
        let bench = f(&map, "bench");
        map.add_furniture(bench, Pos::new(3, 2, 0), false).unwrap();
        map.add_furniture(f(&map, "crate"), Pos::new(4, 1, 0), false)
            .unwrap();
        assert_eq!(
            map.furniture[0].at,
            Pos::new(4, 1, 0),
            "the crate comes first"
        );
        assert_eq!(
            map.add_furniture(bench, Pos::new(5, 1, 0), false),
            Err(EditError::NotFloor(Pos::new(5, 1, 0)))
        );
        assert_eq!(
            map.add_furniture(bench, Pos::new(2, 2, 0), false),
            Err(EditError::InTheWay(Pos::new(3, 2, 0)))
        );
        survives_saving(&map);
        assert_eq!(
            map.remove_furniture(Pos::new(4, 2, 0)).map(|p| p.kind),
            Some(bench)
        );
        assert_eq!(map.remove_furniture(Pos::new(4, 2, 0)), None);
    }

    #[test]
    fn the_start_is_only_under_furniture_one_tile_big_you_can_stand_in() {
        let mut map = room();
        let start = map.player_start;
        assert_eq!(
            map.add_furniture(f(&map, "crate"), start, false),
            Err(EditError::InTheWay(start))
        );
        assert_eq!(
            map.add_furniture(f(&map, "bench"), start, false),
            Err(EditError::InTheWay(start))
        );
        map.add_furniture(f(&map, "stool"), start, false).unwrap();
        let bench = Pos::new(2, 2, 0);
        map.add_furniture(f(&map, "bench"), bench, false).unwrap();
        assert_eq!(map.move_start(bench), Err(EditError::InTheWay(bench)));
        let wall = Pos::new(0, 0, 0);
        assert_eq!(map.move_start(wall), Err(EditError::NotFloor(wall)));
        map.move_start(Pos::new(4, 1, 0)).unwrap();
        map.move_start(start).unwrap();
        survives_saving(&map);
    }

    #[test]
    fn items_lie_on_floor_and_go_in_containers_that_have_room() {
        let mut map = room();
        let here = Pos::new(2, 1, 0);
        map.put_item(Pos::new(4, 2, 0), item(&map, "scrap"))
            .unwrap();
        map.put_item(here, item(&map, "cell")).unwrap();
        assert_eq!(map.floor_items[0].at, here, "in reading order");
        assert_eq!(
            map.put_item(Pos::new(0, 0, 0), item(&map, "scrap")),
            Err(EditError::NotFloor(Pos::new(0, 0, 0)))
        );
        let cabinet = Pos::new(3, 2, 0);
        assert_eq!(
            map.put_in_furniture(cabinet, item(&map, "scrap")),
            Err(EditError::NoContainer(cabinet))
        );
        map.add_furniture(f(&map, "crate"), Pos::new(1, 2, 0), false)
            .unwrap();
        assert_eq!(
            map.put_in_furniture(Pos::new(1, 2, 0), item(&map, "scrap")),
            Err(EditError::NoContainer(Pos::new(1, 2, 0)))
        );
        map.add_furniture(f(&map, "cabinet"), cabinet, false)
            .unwrap();
        map.put_in_furniture(cabinet, item(&map, "cell")).unwrap();
        assert_eq!(
            map.put_in_furniture(cabinet, item(&map, "suit")),
            Err(EditError::TooFull(cabinet))
        );
        survives_saving(&map);
        assert_eq!(map.take_items(here).len(), 1);
        assert!(map.take_items(here).is_empty());
    }

    #[test]
    fn a_decks_air_refills_every_tile_and_must_be_in_range() {
        let mut map = room();
        let air = DeckAir {
            pressure_percent: 50,
            celsius: -5,
        };
        map.set_deck_air(0, air).unwrap();
        assert_eq!(
            map.map.air(Pos::new(2, 2, 0)),
            Some(Mix::STANDARD.scaled(50))
        );
        assert_eq!(map.deck_air(0), air);
        survives_saving(&map);
        let bad = [
            (
                0,
                DeckAir {
                    pressure_percent: 201,
                    celsius: 0,
                },
            ),
            (
                0,
                DeckAir {
                    pressure_percent: 100,
                    celsius: 500,
                },
            ),
            (1, air),
            (-1, air),
        ];
        for (z, air) in bad {
            assert_eq!(map.set_deck_air(z, air), Err(EditError::BadAir));
        }
    }

    #[test]
    fn a_map_built_without_deck_air_gets_it_as_it_is_edited() {
        let mut map = room();
        map.deck_air.clear();
        assert_eq!(
            map.deck_air(0),
            DeckAir {
                pressure_percent: 100,
                celsius: 20
            }
        );
        map.set_deck_air(
            0,
            DeckAir {
                pressure_percent: 80,
                celsius: 20,
            },
        )
        .unwrap();
        assert_eq!(map.deck_air.len(), 1);
    }

    #[test]
    fn every_error_says_what_is_wrong() {
        let p = Pos::new(1, 2, 0);
        let errors = [
            (
                EditError::OffMap(p),
                "deck 0, row 2, column 1 is off the map",
            ),
            (EditError::NoSuchContent, "no such thing"),
            (EditError::NotFloor(p), "isn't floor"),
            (EditError::InTheWay(p), "in the way"),
            (EditError::NoContainer(p), "can hold things"),
            (EditError::TooFull(p), "doesn't fit"),
            (EditError::BadAir, "pressure is 0 to 200%"),
        ];
        for (error, says) in errors {
            assert!(error.to_string().contains(says), "{error}");
        }
    }
}
