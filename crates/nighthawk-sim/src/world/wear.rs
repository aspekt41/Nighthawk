//! Wear and maintenance (decision D89).
//!
//! Part of `World`, as a child module (see `world/build.rs`). Each second
//! the power grid runs, everything that's running wears, if its content
//! (`data/wear/`) says it does: cable on a network power is flowing
//! through, machines drawing power, generators supplying a network that
//! uses it, battery banks charging or draining, and a crank being worked.
//! Wear speeds up as condition falls (`wear::wear_per_second`); the log
//! warns at half and a fifth, and at nothing the thing breaks: broken
//! cable conducts nothing, and a broken machine neither draws nor
//! supplies. The maintain action puts the most worn thing on a tile back
//! to new with tools, and once it's broken, with parts too.

use crate::interact::{self, Blocked};
use crate::pos::Pos;
use crate::wear::{self, CONDITION_FULL, PERCENT, Upkeep, WARN_AT, Wears};

use super::{Event, PowerGrid, World};

/// Something that can wear, by where it is: the structure or the cable of
/// a tile, or a piece of furniture (by number).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Structure(Pos),
    Cable(Pos),
    Piece(usize),
}

/// What kind of thing a part is, for naming it: a structure, a kind of
/// cable or a kind of furniture, by number in the world's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Structure(u16),
    Cable(u16),
    Furniture(u16),
}

impl World {
    /// What kind of thing `part` is, and where it is, if it's there.
    pub fn part_kind(&self, part: Part) -> Option<(PartKind, Pos)> {
        match part {
            Part::Structure(p) => Some((PartKind::Structure(self.map.structure_index(p)?), p)),
            Part::Cable(p) => Some((PartKind::Cable(self.map.cable_at(p)?), p)),
            Part::Piece(n) => {
                let piece = self.furniture.pieces().get(n)?;
                Some((PartKind::Furniture(piece.kind), piece.at))
            }
        }
    }

    /// How `part` wears and is kept going, if it does.
    pub fn upkeep(&self, part: Part) -> Option<&Upkeep> {
        let content = &self.content;
        let wears = match self.part_kind(part)?.0 {
            PartKind::Structure(n) => {
                Wears::Structure(&content.structures().get(usize::from(n))?.id)
            }
            PartKind::Cable(n) => Wears::Cable(&content.cables().get(usize::from(n))?.id),
            PartKind::Furniture(n) => {
                Wears::Furniture(&content.furniture().get(usize::from(n))?.id)
            }
        };
        content.wear().of(wears)
    }

    /// The condition of `part`: full for anything that isn't there.
    pub fn condition(&self, part: Part) -> u32 {
        match part {
            Part::Structure(p) => self.map.condition(p),
            Part::Cable(p) => self.map.cable_condition(p),
            Part::Piece(n) => self
                .furniture
                .pieces()
                .get(n)
                .map_or(CONDITION_FULL, |p| p.condition),
        }
    }

    fn set_condition(&mut self, part: Part, condition: u32) {
        match part {
            Part::Structure(p) => self.map.set_condition(p, false, condition),
            Part::Cable(p) => self.map.set_condition(p, true, condition),
            Part::Piece(n) => {
                if let Some(piece) = self.furniture.number_mut(n) {
                    piece.condition = condition;
                }
            }
        }
    }

    /// Everything on the tile at `p` that wears, with its condition: its
    /// structure, its cable, and furniture covering it.
    pub fn wearing_at(&self, p: Pos) -> Vec<(Part, u32)> {
        let piece = self.furniture.number_at(&self.map, p).map(Part::Piece);
        let parts = [Some(Part::Structure(p)), Some(Part::Cable(p)), piece];
        parts
            .into_iter()
            .flatten()
            .filter(|&part| self.part_kind(part).is_some() && self.upkeep(part).is_some())
            .map(|part| (part, self.condition(part)))
            .collect()
    }

    /// What maintaining the tile at `p` would work on: the most worn thing
    /// there that's worn at all.
    pub fn maintain_target(&self, p: Pos) -> Option<Part> {
        let worn = self
            .wearing_at(p)
            .into_iter()
            .filter(|&(_, c)| c < CONDITION_FULL);
        worn.min_by_key(|&(_, c)| c).map(|(part, _)| part)
    }

    /// How long maintaining `part` takes now.
    fn maintain_time(&self, part: Part) -> u32 {
        let seconds = self.upkeep(part).map_or(1, |u| u.seconds);
        wear::maintain_seconds(seconds, self.condition(part))
    }

    /// Why the tile at `p` can't be maintained, if it can't: nothing there
    /// is worn (`NotPossible`), a tool falls short, or it's broken and
    /// parts to repair it aren't at hand.
    pub fn maintain_blocked(&self, p: Pos) -> Option<Blocked> {
        let Some(part) = self.maintain_target(p) else {
            return Some(Blocked::NotPossible);
        };
        let upkeep = self.upkeep(part)?;
        let seconds = self.maintain_time(part);
        interact::short_of(self, &upkeep.needs, seconds).or_else(|| {
            let broken = self.condition(part) == 0;
            broken
                .then(|| self.ingredients(&upkeep.repair).err())
                .flatten()
        })
    }

    /// Maintains the most worn thing on the tile at `p`, if nothing blocks
    /// it: its time passes, its tools draw power, it takes its parts if it
    /// was broken, and it's as good as new. Blacking out stops the work.
    pub(super) fn maintain(&mut self, p: Pos) -> Vec<Event> {
        let Some(part) = self.maintain_target(p) else {
            return Vec::new();
        };
        let upkeep = self
            .upkeep(part)
            .cloned()
            .expect("only what wears is a target");
        let broken = self.condition(part) == 0;
        let parts = match broken {
            true => self.ingredients(&upkeep.repair).expect("checked"),
            false => Vec::new(),
        };
        let seconds = self.maintain_time(part);
        let mut events = Vec::new();
        self.pass_time(u64::from(seconds), &mut events);
        if !self.is_conscious() {
            return events;
        }
        let tools: Vec<(String, u8)> = upkeep.needs.into_iter().collect();
        self.draw_power(&tools, seconds);
        self.use_items(parts);
        self.set_condition(part, CONDITION_FULL);
        if let Some((kind, at)) = self.part_kind(part) {
            events.push(Event::Maintained {
                kind,
                at,
                repaired: broken,
            });
        }
        events
    }

    /// Everything running this second in `grid`: cable on networks power
    /// flows through, generators supplying them, machines drawing power,
    /// batteries charging or draining, and the crank being worked.
    fn running(&self, grid: &PowerGrid) -> Vec<Part> {
        let flowing = |n: u32| {
            let budget = grid.budgets.get(n as usize);
            budget.is_some_and(|b| b.used_w > 0 || b.battery_w != 0)
        };
        let mut parts = Vec::new();
        // Only the tiles with cable on a network, which the wiring lists,
        // not every tile on the map.
        for &(i, n, supplier) in &grid.wiring.cables {
            if !flowing(n) {
                continue;
            }
            let p = self.map.pos_of(i);
            parts.push(Part::Cable(p));
            if supplier {
                parts.push(Part::Structure(p));
            }
        }
        let tiles = self.map.tile_count();
        let slot_part = |slot: usize| match slot.checked_sub(tiles) {
            None => Part::Structure(self.map.pos_of(slot)),
            Some(n) => Part::Piece(n),
        };
        parts.extend(grid.drawing.iter().map(|&(slot, _)| slot_part(slot)));
        let flows = grid.flows.iter().filter(|&&(_, joules)| joules != 0);
        parts.extend(flows.map(|&(n, _)| Part::Piece(n)));
        parts.extend(self.cranking.map(Part::Piece));
        parts
    }

    /// One second of wear on everything running in `grid`, with a warning
    /// as each thing falls past half and a fifth, and when it breaks.
    pub(super) fn wear_running(&mut self, grid: &PowerGrid, events: &mut Vec<Event>) {
        for part in self.running(grid) {
            // Only what has a wear entry wears; anything with one is there
            // to be named.
            let (Some(days), Some((kind, at))) = (
                self.upkeep(part).map(|u| u.days_per_percent),
                self.part_kind(part),
            ) else {
                continue;
            };
            let before = self.condition(part);
            let after = before.saturating_sub(wear::wear_per_second(days, before));
            self.set_condition(part, after);
            let passed = WARN_AT
                .iter()
                .find(|&&w| before >= w * PERCENT && after < w * PERCENT);
            if let Some(&percent) = passed {
                events.push(Event::Worn { kind, at, percent });
            }
            if before > 0 && after == 0 {
                events.push(Event::BrokeDown { kind, at });
            }
        }
    }

    /// The parts it takes to repair `part` once it's broken, as items to
    /// name: each item type and how many.
    pub fn repair_parts(&self, part: Part) -> Vec<(u16, u32)> {
        let Some(upkeep) = self.upkeep(part) else {
            return Vec::new();
        };
        let named = upkeep.repair.iter().filter_map(|u| {
            let kind = self.content.item_type_index(&u.item)?;
            Some((kind, u.count))
        });
        named.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::tests::MAINTAIN;
    use crate::item::Item;
    use crate::map_file::parse_map_for_tests as parse_map;
    use crate::world::Command;

    /// A lit room with a running generator `G` and a bulb `b` in its top
    /// wall, wired together if `wired`, and a test heater `H` on the floor
    /// wired to them: the player stands at (2, 1), between the bulb and
    /// the heater, in the test suit. The test bulb, heater and cable wear
    /// (see `wear::tests`); the generator doesn't.
    ///
    /// ```text
    /// #G*b#
    /// #.@H#
    /// #####
    /// ```
    fn room(wired: bool) -> World {
        let rows = ["#G*b#", "#.@H#", "#####"];
        let wiring = if wired { [" ===", "   ="] } else { ["", ""] };
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "suit" }} ],
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp", "G": "generator",
                               "b": "bulb",
                               "H": {{ "structure": "floor", "furniture": "heater" }} }},
                  "wiring_legend": {{ "=": "cable" }},
                  "decks": [ {{ "rows": {rows:?}, "temperature": 5, "wiring": {wiring:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 4)
    }

    const BULB: Pos = Pos::new(3, 0, 0);
    const GENERATOR: Pos = Pos::new(1, 0, 0);
    const HEATER: Part = Part::Piece(0);

    /// Gives the test cutter SCREW 1, what the test bulb and cable take to
    /// maintain, and puts one in the suit's pocket.
    fn carry_a_screwdriver(world: &mut World) {
        let cutter = &mut world.content.item_types.list_mut()[1];
        cutter.qualities.insert("SCREW".into(), 1);
        let item = Item::new(1, 0, world.item_types());
        world.worn[0].pockets[0].push(item);
    }

    fn wait(world: &mut World, times: usize) -> Vec<Event> {
        (0..times)
            .flat_map(|_| world.apply(Command::Wait))
            .collect()
    }

    #[test]
    fn what_runs_wears_and_what_does_not_run_does_not() {
        let mut world = room(true);
        wait(&mut world, 12);
        let one_second = wear::wear_per_second(1, CONDITION_FULL);
        assert_eq!(
            world.condition(Part::Structure(BULB)),
            CONDITION_FULL - 60 * one_second
        );
        assert!(
            world.condition(HEATER) < CONDITION_FULL,
            "the heater draws on a cold day"
        );
        assert!(world.condition(Part::Cable(BULB)) < CONDITION_FULL);
        assert_eq!(
            world.condition(Part::Structure(GENERATOR)),
            CONDITION_FULL,
            "the test generator never wears"
        );
        // Not wired, nothing runs, so nothing wears.
        let mut idle = room(false);
        wait(&mut idle, 12);
        assert_eq!(idle.condition(Part::Structure(BULB)), CONDITION_FULL);
        assert_eq!(idle.condition(HEATER), CONDITION_FULL);
    }

    #[test]
    fn the_log_warns_at_half_and_a_fifth_and_when_it_breaks() {
        let mut world = room(true);
        let bulb = Part::Structure(BULB);
        let kind = world.part_kind(bulb).unwrap().0;
        for (percent, expected) in [
            (
                50,
                Event::Worn {
                    kind,
                    at: BULB,
                    percent: 50,
                },
            ),
            (
                20,
                Event::Worn {
                    kind,
                    at: BULB,
                    percent: 20,
                },
            ),
        ] {
            world.set_condition(bulb, percent * PERCENT + 1);
            let events = world.apply(Command::Wait);
            assert!(events.contains(&expected), "{events:?}");
        }
        world.set_condition(bulb, 1);
        let events = world.apply(Command::Wait);
        assert!(
            events.contains(&Event::BrokeDown { kind, at: BULB }),
            "{events:?}"
        );
        assert!(world.is_unpowered(BULB), "a broken bulb is dark");
        // Broken, it draws nothing, so it wears no further.
        assert_eq!(world.condition(bulb), 0);
    }

    #[test]
    fn broken_cable_conducts_nothing_and_a_broken_machine_draws_nothing() {
        let mut world = room(true);
        world.set_condition(Part::Cable(Pos::new(2, 0, 0)), 0);
        let grid = world.power_grid();
        assert!(
            world.is_unpowered_in(&grid, BULB),
            "cut off from the generator"
        );
        let cut = world.cable_state(&grid, Pos::new(2, 0, 0));
        assert_eq!(cut, Some(crate::world::CableState::Broken));
        let mut world = room(true);
        world.set_condition(HEATER, 0);
        assert!(!world.piece_powered(&world.power_grid(), 0));
        let mut dead = room(true);
        dead.set_condition(Part::Structure(GENERATOR), 0);
        assert!(
            !dead.grid_has_power(),
            "a broken generator supplies nothing"
        );
    }

    #[test]
    fn maintaining_puts_the_most_worn_thing_on_a_tile_back_to_new() {
        let mut world = room(true);
        carry_a_screwdriver(&mut world);
        world.set_condition(Part::Structure(BULB), 40 * PERCENT);
        world.set_condition(Part::Cable(BULB), 90 * PERCENT);
        assert_eq!(world.maintain_target(BULB), Some(Part::Structure(BULB)));
        assert_eq!(world.wearing_at(BULB).len(), 2);
        let start = world.seconds();
        let events = world.apply(Command::Interact {
            at: BULB,
            action: MAINTAIN,
        });
        let kind = world.part_kind(Part::Structure(BULB)).unwrap().0;
        assert!(events.contains(&Event::Maintained {
            kind,
            at: BULB,
            repaired: false
        }));
        assert_eq!(world.condition(Part::Structure(BULB)), CONDITION_FULL);
        assert!(world.seconds() - start >= 60, "60% of the bulb's 100 s");
        // Then the cable.
        assert_eq!(world.maintain_target(BULB), Some(Part::Cable(BULB)));
    }

    #[test]
    fn something_broken_needs_its_parts_as_well_as_its_tools() {
        let mut world = room(true);
        world.set_condition(Part::Structure(BULB), 0);
        let maintain = |world: &mut World| {
            world.apply(Command::Interact {
                at: BULB,
                action: MAINTAIN,
            })
        };
        let needs = maintain(&mut world);
        assert!(
            matches!(
                needs[..],
                [Event::Unable {
                    blocked: Blocked::Needs { .. },
                    ..
                }]
            ),
            "{needs:?}"
        );
        carry_a_screwdriver(&mut world);
        let missing = maintain(&mut world);
        // (Then the cutter you now carry gives you an idea.)
        assert!(
            matches!(
                missing[0],
                Event::Unable {
                    blocked: Blocked::Missing { .. },
                    ..
                }
            ),
            "{missing:?}"
        );
        let scrap = Item::new(2, 0, world.item_types());
        world.worn[0].pockets[1].push(scrap);
        let events = maintain(&mut world);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Maintained { repaired: true, .. }))
        );
        assert_eq!(world.carried_count(2), 0, "the scrap went into it");
        assert!(!world.is_unpowered(BULB), "lit again");
        assert_eq!(world.repair_parts(Part::Structure(BULB)), [(2, 1)]);
    }

    #[test]
    fn nothing_worn_there_is_nothing_to_maintain() {
        let mut world = room(true);
        assert_eq!(world.maintain_target(BULB), None);
        assert_eq!(world.maintain_blocked(BULB), Some(Blocked::NotPossible));
        let events = world.apply(Command::Interact {
            at: BULB,
            action: MAINTAIN,
        });
        assert!(matches!(
            events[..],
            [Event::Unable {
                blocked: Blocked::NotPossible,
                ..
            }]
        ));
        assert!(world.maintain(BULB).is_empty());
        assert_eq!(world.part_kind(Part::Piece(9)), None);
        assert_eq!(world.condition(Part::Piece(9)), CONDITION_FULL);
        assert!(world.upkeep(Part::Structure(GENERATOR)).is_none());
        assert!(world.repair_parts(Part::Structure(GENERATOR)).is_empty());
        world.set_condition(Part::Piece(9), 0); // no such piece: nothing happens
    }

    #[test]
    fn the_heater_wears_and_comes_back_by_maintaining_its_tile() {
        let mut world = room(true);
        world.set_condition(HEATER, 30 * PERCENT);
        let at = Pos::new(3, 1, 0);
        assert_eq!(world.maintain_target(at), Some(HEATER));
        // The test heater needs no tools.
        let events = world.apply(Command::Interact {
            at,
            action: MAINTAIN,
        });
        let kind = world.part_kind(HEATER).unwrap().0;
        assert!(
            events.contains(&Event::Maintained {
                kind,
                at,
                repaired: false
            }),
            "{events:?}"
        );
    }

    #[test]
    fn a_save_with_better_than_new_furniture_is_inconsistent() {
        let mut world = room(true);
        world.furniture.number_mut(0).unwrap().condition = CONDITION_FULL + 1;
        let error = world.check_consistent().unwrap_err();
        assert!(error.contains("better than new"), "{error}");
    }

    #[test]
    fn blacking_out_while_maintaining_leaves_it_as_it_was() {
        let mut world = room(true);
        carry_a_screwdriver(&mut world);
        world.set_condition(Part::Structure(BULB), PERCENT);
        // No air anywhere: you're out in well under the bulb's 100 s.
        for p in world.map.positions().collect::<Vec<_>>() {
            world.map.set_air(p, crate::air::Mix::VACUUM);
        }
        let events = world.apply(Command::Interact {
            at: BULB,
            action: MAINTAIN,
        });
        assert!(
            events.iter().any(|e| matches!(e, Event::BlackedOut(_))),
            "{events:?}"
        );
        assert!(world.condition(Part::Structure(BULB)) < CONDITION_FULL);
    }
}
