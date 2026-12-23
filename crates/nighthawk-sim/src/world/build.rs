//! Building things on the ship (decisions D74 and D75).
//!
//! This is part of `World`, split out of `world.rs` to keep that file
//! readable: a file `world/build.rs` beside `world.rs` is a *child module*
//! of `world` (declared there with `mod build;`), and a child module may
//! use its parent's private fields. So the `impl World` block below works
//! just as if it were written in `world.rs`.
//!
//! You choose a construction (`data/constructions/`) and a tile beside
//! you. If you know it, the tile suits it, and you have its tools and
//! items at hand, its time passes, its items are used up, and the tile
//! becomes its structure, or its furniture stands there.

use crate::construction::{Builds, Construction};
use crate::craft::CraftMaterial;
use crate::furniture::Piece;
use crate::interact::{self, Blocked};
use crate::item::{Item, ItemRef};
use crate::pos::Pos;

use super::{Event, REACH, World};

impl World {
    /// The constructions the player knows, by number, in list order:
    /// those using any kind of item they.ve carried (D82).
    pub fn known_constructions(&self) -> Vec<u16> {
        (0..)
            .zip(self.content.constructions())
            .filter(|(_, c)| self.knows_uses(&c.uses))
            .map(|(number, _)| number)
            .collect()
    }

    /// Why construction number `construction` can't be built now,
    /// wherever it goes: there's no such construction, the player doesn't
    /// know it, a tool falls short, or they don't have enough of something
    /// it uses at hand, in that order. The build screen shows it.
    pub fn build_blocked(&self, construction: u16) -> Option<Blocked> {
        self.build_blocked_picked(construction, &[])
    }

    /// The same, building it from `picks` (see
    /// [`Command::BuildWith`](super::Command::BuildWith), D84).
    pub fn build_blocked_picked(
        &self,
        construction: u16,
        picks: &[Option<ItemRef>],
    ) -> Option<Blocked> {
        let Some(c) = self.content.constructions().get(usize::from(construction)) else {
            return Some(Blocked::NotPossible);
        };
        if !self.knows_uses(&c.uses) {
            return Some(Blocked::NotKnown);
        }
        interact::short_of(self, &c.needs, c.seconds)
            .or_else(|| self.ingredients_picked(&c.uses, picks).err())
    }

    /// What could fill each row of what construction number
    /// `construction` uses (D84), as [`World::craft_choices`] does for a
    /// craft. Empty for no such construction.
    pub fn build_choices(&self, construction: u16) -> Vec<Vec<(ItemRef, u32)>> {
        let constructions = self.content.constructions();
        constructions
            .get(usize::from(construction))
            .map_or_else(Vec::new, |c| self.choices_for(&c.uses))
    }

    /// Why construction number `construction` can't be built on the tile
    /// at `at`: as [`World::build_blocked`], with what's wrong with the
    /// place checked after knowing it and before the tools, since that's
    /// the first thing to fix.
    pub fn build_blocked_at(&self, construction: u16, at: Pos) -> Option<Blocked> {
        self.build_blocked_at_picked(construction, at, &[])
    }

    /// The same, building it from `picks`.
    pub fn build_blocked_at_picked(
        &self,
        construction: u16,
        at: Pos,
        picks: &[Option<ItemRef>],
    ) -> Option<Blocked> {
        let Some(c) = self.content.constructions().get(usize::from(construction)) else {
            return Some(Blocked::NotPossible);
        };
        if !self.knows_uses(&c.uses) {
            return Some(Blocked::NotKnown);
        }
        self.place_blocked(c, at)
            .or_else(|| self.build_blocked_picked(construction, picks))
    }

    /// What's wrong with building `c` with its first tile at `at`: you
    /// can't see it, it's out of reach, or one of the tiles it would cover
    /// is out of sight, where you stand, not something it can be built on,
    /// taken by furniture, or has things lying on it.
    fn place_blocked(&self, c: &Construction, at: Pos) -> Option<Blocked> {
        if !self.is_visible(at) {
            return Some(Blocked::CantSee);
        }
        if !self.player.steps_to(at).is_some_and(|d| d <= REACH) {
            return Some(Blocked::TooFar { reach: REACH });
        }
        let Some(tiles) = self.footprint(c, at) else {
            return Some(Blocked::NotPossible);
        };
        tiles.into_iter().find_map(|p| self.tile_blocked(c, p))
    }

    /// What's wrong with one tile `c` would cover, if anything. Cable runs
    /// under whatever is there, so for cable only the structure matters,
    /// and that there's no cable already.
    fn tile_blocked(&self, c: &Construction, p: Pos) -> Option<Blocked> {
        let suits = |s: &crate::structure::Structure| c.on.contains(&s.id);
        if let Builds::Cable(_) = c.builds() {
            return match (
                self.structure_at(p).is_some_and(suits),
                self.map.cable_at(p),
            ) {
                (false, _) => Some(Blocked::NotPossible),
                (true, Some(_)) => Some(Blocked::Occupied),
                (true, None) => None,
            };
        }
        if !self.is_visible(p) {
            Some(Blocked::CantSee)
        } else if p == self.player {
            Some(Blocked::StandingInIt)
        } else if !self.structure_at(p).is_some_and(suits) {
            Some(Blocked::NotPossible)
        } else if self.furniture_at(p).is_some() {
            Some(Blocked::Occupied)
        } else if self.items_at(p).next().is_some() {
            Some(Blocked::Cluttered)
        } else {
            None
        }
    }

    /// The tiles `c` would cover with its first (top-left) tile at `at`:
    /// that one for a structure or cable, every tile of the piece for
    /// furniture. `None` if it names furniture that isn't in the content.
    fn footprint(&self, c: &Construction, at: Pos) -> Option<Vec<Pos>> {
        match c.builds() {
            Builds::Structure(_) | Builds::Cable(_) => Some(vec![at]),
            Builds::Furniture(id) => {
                let (kind, piece) = self.new_piece(id, at, None)?;
                Some(piece.tiles(kind).collect())
            }
        }
    }

    /// A new, empty piece of the furniture `id` at `at`, unturned, made of
    /// `material` (or the kind's own), with its kind.
    fn new_piece(
        &self,
        id: &str,
        at: Pos,
        material: Option<u16>,
    ) -> Option<(&crate::furniture::FurnitureType, Piece)> {
        let number = self.content.furniture_index(id)?;
        let kind = &self.content.furniture()[usize::from(number)];
        let material = material.or_else(|| self.content.material_index(&kind.material))?;
        let piece = Piece {
            kind: number,
            material,
            at,
            turned: false,
            contents: Vec::new(),
            stored_j: 0,
            condition: crate::wear::CONDITION_FULL,
        };
        Some((kind, piece))
    }

    /// Builds construction number `number` at `at`, if nothing blocks it:
    /// its time passes, its tools draw power, its items are used up, and
    /// what it builds is there. If the player blacks out while working,
    /// nothing is built and nothing used up, as with recipes.
    pub(super) fn build(&mut self, number: u16, at: Pos, picks: &[Option<ItemRef>]) -> Vec<Event> {
        if let Some(blocked) = self.build_blocked_at_picked(number, at, picks) {
            return vec![Event::CannotBuild {
                construction: number,
                blocked,
            }];
        }
        let c = self.content.constructions()[usize::from(number)].clone();
        let ingredients = self
            .ingredients_picked(&c.uses, picks)
            .expect("construction was checked");
        let mut events = Vec::new();
        self.pass_time(u64::from(c.seconds), &mut events);
        if !self.is_conscious() {
            return events;
        }
        let tools: Vec<(String, u8)> = c.needs.clone().into_iter().collect();
        self.draw_power(&tools, c.seconds);
        let used = self.use_items(ingredients);
        self.put_up(&c, at, &used);
        events.push(Event::Built {
            construction: number,
            at,
        });
        events
    }

    /// Puts what `c` builds at `at`: of its own material, or of the first
    /// item `used` if it says so.
    fn put_up(&mut self, c: &Construction, at: Pos, used: &[Item]) {
        let from_used = match (c.material, used.first()) {
            (CraftMaterial::FromUsed, Some(first)) => Some(first.material),
            _ => None,
        };
        match c.builds() {
            Builds::Structure(id) => {
                let number = self.structure_index_of(id);
                let structure = &self.structures()[usize::from(number)];
                let own = self.content.material_index(&structure.material);
                let tile = structure.tile();
                if let Some(material) = from_used.or(own) {
                    self.map.set_material(at, material);
                }
                self.map.place(at, number, tile);
            }
            Builds::Furniture(id) => {
                let piece = self.new_piece(id, at, from_used).map(|(_, piece)| piece);
                let kinds = self.content.furniture();
                if let Some(piece) = piece {
                    self.furniture.add(piece, &self.map, kinds);
                }
            }
            Builds::Cable(id) => {
                let kind = self.content.cable_index(id);
                self.map.set_cable(at, kind);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use crate::world::Command;

    /// The test constructions (see `construction::tests`) by number.
    const WALL: u16 = 0;
    const CABINET: u16 = 1;
    const BENCH: u16 = 2;
    const CABLE: u16 = 3;
    /// The test items' numbers.
    const SCRAP: u16 = 2;
    const CUTTER: u16 = 1;
    /// Test materials: steel, and a hard alloy, both metal.
    const STEEL: u16 = 0;
    const ALLOY: u16 = 1;

    /// A lit room, the player in a suit with a screwdriver's worth of
    /// SCREW nowhere yet:
    ///
    /// ```text
    /// ##*###
    /// #.@..#
    /// #....#
    /// ######
    /// ```
    fn room() -> World {
        room_with(&["##*###", "#.@..#", "#....#", "######"], "")
    }

    /// A room drawn by `rows` with more `legend` entries, the player
    /// wearing the test suit.
    fn room_with(rows: &[&str], legend: &str) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "suit" }} ],
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp" {legend} }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 7)
    }

    /// Puts `count` items of type `kind`, material `material`, in the
    /// suit's pockets, and remembers having carried them.
    fn carry(world: &mut World, kind: u16, material: u16, count: usize) {
        for _ in 0..count {
            let item = Item::new(kind, material, world.item_types());
            world.worn[0].pockets[0].push(item);
        }
        world.remember_carried();
    }

    fn build(world: &mut World, construction: u16, at: Pos) -> Vec<Event> {
        let events = world.apply(Command::Build { construction, at });
        events
            .into_iter()
            .filter(|e| !matches!(e, Event::Ambient(_)))
            .collect()
    }

    const EAST: Pos = Pos::new(3, 1, 0);

    #[test]
    fn you_know_a_construction_once_you_have_carried_what_it_uses() {
        let mut world = room();
        assert_eq!(world.known_constructions(), [BENCH], "it uses nothing");
        assert_eq!(world.build_blocked(WALL), Some(Blocked::NotKnown));
        assert_eq!(world.build_blocked_at(WALL, EAST), Some(Blocked::NotKnown));
        carry(&mut world, SCRAP, STEEL, 1);
        assert_eq!(world.known_constructions(), [WALL, CABINET, BENCH, CABLE]);
        assert_eq!(world.build_blocked(99), Some(Blocked::NotPossible));
        assert_eq!(world.build_blocked_at(99, EAST), Some(Blocked::NotPossible));
    }

    #[test]
    fn carrying_its_last_ingredient_says_you_have_ideas_for_building() {
        let mut world = room_with(&["#*#", "#@#", "#s#", "###"], r#", "s": "floor""#);
        let json_scrap = Item::new(SCRAP, STEEL, world.item_types());
        world.floor_items.push(crate::item::FloorItem {
            at: Pos::new(1, 1, 0),
            item: json_scrap,
        });
        let pick_up = crate::action::tests::PICK_UP;
        let events = world.apply(Command::Interact {
            at: Pos::new(1, 1, 0),
            action: pick_up,
        });
        assert!(
            events.contains(&Event::InspiredToBuild {
                item: SCRAP,
                builds: 3
            }),
            "{events:?}"
        );
        // Only the first time.
        carry(&mut world, SCRAP, STEEL, 1);
        assert!(world.remember_carried().is_empty());
    }

    #[test]
    fn building_a_wall_uses_its_items_takes_its_time_and_is_made_of_them() {
        let mut world = room();
        carry(&mut world, SCRAP, ALLOY, 1);
        carry(&mut world, SCRAP, STEEL, 1);
        assert_eq!(
            world.build_blocked(WALL),
            Some(Blocked::Needs {
                quality: 2,
                level: 1
            }),
            "it needs SCREW 1"
        );
        // No screwdriver in the test items: give the cutter SCREW 1.
        world.content.item_types.list_mut()[usize::from(CUTTER)]
            .qualities
            .insert("SCREW".into(), 1);
        carry(&mut world, CUTTER, STEEL, 1);
        assert_eq!(world.build_blocked(WALL), None);
        let events = build(&mut world, WALL, EAST);
        assert_eq!(
            events,
            [Event::Built {
                construction: WALL,
                at: EAST
            }]
        );
        assert_eq!(world.seconds(), 60);
        assert_eq!(world.carried_count(SCRAP), 0, "both scraps used");
        assert_eq!(world.structure_at(EAST).unwrap().id, "wall");
        assert!(!world.map().get(EAST).unwrap().is_walkable());
        let alloy = &world.materials()[usize::from(ALLOY)].id;
        assert_eq!(
            &world.material_at(EAST).unwrap().id,
            alloy,
            "the first used"
        );
        assert_eq!(world.carried_count(CUTTER), 1, "tools aren't used up");
    }

    #[test]
    fn a_wall_from_two_kinds_of_scrap_can_be_built_of_the_one_you_pick() {
        let mut world = room();
        world.content.item_types.list_mut()[usize::from(CUTTER)]
            .qualities
            .insert("SCREW".into(), 1);
        carry(&mut world, CUTTER, STEEL, 1);
        carry(&mut world, SCRAP, STEEL, 2);
        carry(&mut world, SCRAP, ALLOY, 2);
        let scrap = |material| ItemRef {
            kind: SCRAP,
            material,
        };
        assert_eq!(
            world.build_choices(WALL),
            [vec![(scrap(STEEL), 2), (scrap(ALLOY), 2)]]
        );
        assert!(world.build_choices(99).is_empty());
        let mut picks = [None; crate::world::PICK_ROWS];
        picks[0] = Some(scrap(STEEL));
        let events = world.apply(Command::BuildWith {
            construction: WALL,
            at: EAST,
            picks,
        });
        assert!(events.contains(&Event::Built {
            construction: WALL,
            at: EAST
        }));
        let steel = &world.materials()[usize::from(STEEL)].id;
        assert_eq!(&world.material_at(EAST).unwrap().id, steel, "the pick");
        assert_eq!(world.carried_count(SCRAP), 2, "the alloy is left");
        // Steel is gone now: picking it again is refused.
        assert!(matches!(
            world.build_blocked_picked(WALL, &picks),
            Some(Blocked::Missing { have: 0, .. })
        ));
    }

    #[test]
    fn furniture_is_built_of_its_own_material_on_every_tile_it_covers() {
        let mut world = room();
        let at = Pos::new(3, 2, 0);
        let events = build(&mut world, BENCH, at);
        assert_eq!(
            events,
            [Event::Built {
                construction: BENCH,
                at
            }]
        );
        assert_eq!(world.seconds(), 10);
        let bench = world.content().furniture_index("bench").unwrap();
        for p in [at, Pos::new(4, 2, 0)] {
            let piece = world.furniture_at(p).expect("the bench covers it");
            assert_eq!((piece.kind, piece.at, piece.material), (bench, at, STEEL));
        }
        assert!(world.check_consistent().is_ok());
        // It survives saving, as any furniture does.
        let text = crate::save::save_to_string(&world);
        let loaded = crate::save::load_from_str(&text).unwrap();
        assert_eq!(loaded.state_hash(), world.state_hash());
    }

    #[test]
    fn a_place_that_does_not_suit_it_says_why_and_costs_no_time() {
        let mut world = room_with(
            &["##*###", "#.@c.#", "#..i.#", "######"],
            r#", "c": { "structure": "floor", "furniture": "crate" },
                 "i": { "structure": "floor", "items": [ { "item": "scrap" } ] }"#,
        );
        carry(&mut world, SCRAP, STEEL, 2);
        let cases = [
            (Pos::new(2, 0, 0), Blocked::NotPossible, "on a wall"),
            (Pos::new(2, 1, 0), Blocked::StandingInIt, "your own tile"),
            (Pos::new(3, 1, 0), Blocked::Occupied, "the crate is there"),
            (Pos::new(3, 2, 0), Blocked::Cluttered, "scrap lies there"),
            (Pos::new(4, 2, 0), Blocked::TooFar { reach: 1 }, "two away"),
            (Pos::new(2, 5, 0), Blocked::CantSee, "off the map"),
        ];
        for (at, blocked, why) in cases {
            assert_eq!(world.build_blocked_at(CABINET, at), Some(blocked), "{why}");
            let events = build(&mut world, CABINET, at);
            assert_eq!(
                events,
                [Event::CannotBuild {
                    construction: CABINET,
                    blocked
                }],
                "{why}"
            );
        }
        assert_eq!(world.seconds(), 0);
        assert_eq!(world.carried_count(SCRAP), 2);
    }

    #[test]
    fn every_tile_a_piece_would_cover_must_be_free() {
        // The bench is two tiles across: from (1, 2) it would also cover
        // (2, 2), where the crate is; from (3, 2), the wall at (4, 2).
        let mut world = room_with(
            &["##*##", "#.@.#", "#.c.#", "#####"],
            r#", "c": { "structure": "floor", "furniture": "crate" }"#,
        );
        assert_eq!(
            world.build_blocked_at(BENCH, Pos::new(1, 2, 0)),
            Some(Blocked::Occupied)
        );
        assert_eq!(
            world.build_blocked_at(BENCH, Pos::new(3, 2, 0)),
            Some(Blocked::NotPossible)
        );
        // And not across where you stand.
        assert_eq!(
            world.build_blocked_at(BENCH, Pos::new(1, 1, 0)),
            Some(Blocked::StandingInIt)
        );
        world.apply(Command::Wait);
        assert!(world.furniture().len() == 1);
    }

    #[test]
    fn the_far_tile_of_a_piece_must_be_in_sight_too() {
        // In the dark you see only the tiles beside you: the bench's far
        // tile, two away, can't be seen.
        let world = room_with(&["#####", "#@..#", "#####"], "");
        assert_eq!(
            world.build_blocked_at(BENCH, Pos::new(2, 1, 0)),
            Some(Blocked::CantSee)
        );
    }

    #[test]
    fn missing_items_block_building_and_blacking_out_builds_nothing() {
        let mut world = room();
        carry(&mut world, SCRAP, STEEL, 1);
        let short = world.build_blocked(WALL);
        assert!(matches!(short, Some(Blocked::Needs { .. })), "{short:?}");
        // The cabinet uses one scrap: fine. Then black out mid-way.
        world.breath = 1;
        let air = crate::air::Mix::default();
        for p in world.map.positions().collect::<Vec<_>>() {
            world.map.set_air(p, air);
        }
        let events = build(&mut world, CABINET, EAST);
        assert!(!world.is_conscious());
        assert!(events.iter().all(|e| !matches!(e, Event::Built { .. })));
        assert!(world.furniture().is_empty(), "nothing built");
        assert_eq!(world.carried_count(SCRAP), 1, "nothing used up");
    }

    #[test]
    fn cable_runs_under_what_is_there_but_only_through_what_it_says() {
        // A door to the west, a crate to the east and scrap to the south:
        // cable goes under the crate and the scrap, not into the door.
        let mut world = room_with(
            &["##*###", "#+@c.#", "#.i..#", "######"],
            r#", "+": "door", "c": { "structure": "floor", "furniture": "crate" },
                 "i": { "structure": "floor", "items": [ { "item": "scrap" } ] }"#,
        );
        carry(&mut world, SCRAP, STEEL, 2);
        let (door, crate_, scrap) = (Pos::new(1, 1, 0), Pos::new(3, 1, 0), Pos::new(2, 2, 0));
        assert_eq!(
            world.build_blocked_at(CABLE, door),
            Some(Blocked::NotPossible)
        );
        assert_eq!(world.build_blocked_at(CABLE, crate_), None);
        assert_eq!(world.build_blocked_at(CABLE, scrap), None);
        assert_eq!(world.build_blocked_at(CABLE, world.player()), None);
        let events = build(&mut world, CABLE, crate_);
        assert!(events.contains(&Event::Built {
            construction: CABLE,
            at: crate_
        }));
        assert_eq!(world.map.cable_at(crate_), Some(0));
        assert_eq!(
            world.build_blocked_at(CABLE, crate_),
            Some(Blocked::Occupied)
        );
    }

    #[test]
    fn a_save_with_cable_of_a_kind_that_does_not_exist_is_inconsistent() {
        let mut world = room();
        world.map.set_cable(EAST, Some(99));
        let error = world.check_consistent().unwrap_err();
        assert_eq!(error, "a tile has cable of kind 99, but there are only 4");
    }

    #[test]
    fn a_construction_naming_missing_furniture_fits_nowhere() {
        let mut world = room();
        world.content.constructions.list_mut()[usize::from(BENCH)].furniture =
            Some("throne".into());
        assert_eq!(
            world.build_blocked_at(BENCH, EAST),
            Some(Blocked::NotPossible)
        );
    }
}
