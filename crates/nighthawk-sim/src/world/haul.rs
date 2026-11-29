//! Moving one item at a time between your pockets and the places around
//! you (decision D81): the floor of your own tile and of the eight beside
//! it, and the containers (lockers) there. The terminal's move-items
//! screen (`/`) lists these places with [`World::nearby`], and sends
//! [`Command::Take`](super::Command::Take) for an item on the left and
//! `Command::Store` with a [`Place`] for one on the right.
//!
//! Part of `World`, as a child module (see `world/build.rs`).

use crate::interact::Blocked;
use crate::item::{self, Item, ItemContext, ItemPath};
use crate::pos::Pos;

use super::{DROP_SECONDS, Event, FloorItem, ItemAt, Place, TAKE_SECONDS, World};

/// One place within reach that items can lie in or be put into, and what
/// is there now, with where each item is so it can be taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nearby<'a> {
    /// Where an item put here goes: [`Place::Floor`] for a tile's floor,
    /// or [`Place::Furniture`] for a container standing on it.
    pub into: Place,
    /// What's there, in order.
    pub items: Vec<(ItemAt, &'a Item)>,
}

impl World {
    /// Every place within reach, in the order the move-items screen lists
    /// them: for your own tile and then each tile around it (north first,
    /// clockwise), its floor and then any container first found there. A
    /// floor is listed if you could put something down on it (it's yours,
    /// or one you could stand on) or something lies on it; out of sight,
    /// a tile isn't listed at all.
    pub fn nearby(&self) -> Vec<Nearby<'_>> {
        let mut places = Vec::new();
        let mut pieces_seen = Vec::new();
        for p in self.tiles_in_reach() {
            places.extend(self.floor_place(p));
            places.extend(self.container_place(p, &mut pieces_seen));
        }
        places
    }

    /// The floor of the tile at `p` as a place, if it's listed.
    fn floor_place(&self, p: Pos) -> Option<Nearby<'_>> {
        let lying = self.floor_items.iter().enumerate();
        let items: Vec<_> = lying
            .filter(|(_, f)| f.at == p)
            .map(|(i, f)| (ItemAt::Floor(i), &f.item))
            .collect();
        let listed = self.can_put_down_at(p) || !items.is_empty();
        listed.then_some(Nearby {
            into: Place::Floor(p),
            items,
        })
    }

    /// The container standing on `p` as a place, unless there's none or
    /// it's already in `seen` (a locker two tiles wide is listed once).
    fn container_place(&self, p: Pos, seen: &mut Vec<usize>) -> Option<Nearby<'_>> {
        let number = self.furniture.number_at(&self.map, p)?;
        let piece = &self.furniture.pieces()[number];
        let holds = self.content.furniture()[usize::from(piece.kind)].holds_ml > 0;
        if !holds || seen.contains(&number) {
            return None;
        }
        seen.push(number);
        let inside = piece.contents.iter().enumerate();
        let items = inside.map(|(index, item)| {
            (
                ItemAt::Inside {
                    piece: number,
                    index,
                },
                item,
            )
        });
        Some(Nearby {
            into: Place::Furniture(p),
            items: items.collect(),
        })
    }

    /// Whether something could be put down on the floor at `p`: your own
    /// tile, or one you could stand on. (Not a wall, and not under
    /// furniture that's in the way: that would be putting it inside.)
    fn can_put_down_at(&self, p: Pos) -> bool {
        p == self.player || self.can_stand_at(p)
    }

    /// Why the item at `at` can't be taken into your pockets, if it can't:
    /// it isn't lying or inside furniture within reach (`NotPossible`), or
    /// it fits in none of your pockets (`Full`).
    pub fn take_blocked(&self, at: ItemAt) -> Option<Blocked> {
        if matches!(at, ItemAt::Carried(_)) {
            return Some(Blocked::NotPossible);
        }
        let Some(item) = self.item_at(at) else {
            return Some(Blocked::NotPossible);
        };
        // Trying it on a copy of what you wear says whether it would fit,
        // without changing anything.
        let mut worn = self.worn.clone();
        let fits = item::stow(&mut worn, item.clone(), self.item_context()).is_ok();
        (!fits).then_some(Blocked::Full)
    }

    /// Takes the item at `at` into the first pocket it fits in, if nothing
    /// blocks it. With no room, it says so ([`Event::NoRoom`]); either way
    /// a refusal costs no time.
    pub(super) fn take(&mut self, at: ItemAt) -> Vec<Event> {
        match self.take_blocked(at) {
            Some(Blocked::Full) => {
                let id = self.item_at(at).map(Item::id);
                return id.map(Event::NoRoom).into_iter().collect();
            }
            Some(blocked) => return vec![Event::CannotStore(blocked)],
            None => {}
        }
        // `take_blocked` checked it's there, lying or inside, and fits.
        let Some((item, event)) = self.remove_at(at) else {
            return Vec::new();
        };
        // Built from the two fields it needs, so `self.worn` can change
        // while it's borrowed (Rust tracks each field's borrows apart).
        let ctx = ItemContext {
            types: self.content.item_types(),
            materials: self.content.materials(),
        };
        let stowed = item::stow(&mut self.worn, item, ctx);
        debug_assert!(stowed.is_ok(), "checked it fits");
        let mut events = vec![event];
        self.pass_time(TAKE_SECONDS, &mut events);
        events
    }

    /// Takes the item at `at` out of the world, lying or inside furniture,
    /// with the event that says so: `None` for one you carry, or none
    /// there.
    fn remove_at(&mut self, at: ItemAt) -> Option<(Item, Event)> {
        match at {
            ItemAt::Floor(i) => {
                let item = self.floor_items.get(i)?.item.clone();
                self.floor_items.remove(i);
                let id = item.id();
                Some((item, Event::PickedUp(id)))
            }
            ItemAt::Inside { piece, index } => {
                let piece = self.furniture.number_mut(piece)?;
                if index >= piece.contents.len() {
                    return None;
                }
                let item = piece.contents.remove(index);
                let id = item.id();
                Some((
                    item,
                    Event::TookOut {
                        item: id,
                        from: piece.kind,
                    },
                ))
            }
            ItemAt::Carried(_) => None,
        }
    }

    /// Why the carried item at `path` can't be put down on the floor at
    /// `at`, if it can't: there's no such item (`NotPossible`), you can't
    /// see the tile, it's out of reach, or it isn't a floor you could put
    /// something on (`NotPossible`), in that order.
    pub fn drop_blocked(&self, path: ItemPath, at: Pos) -> Option<Blocked> {
        if item::get(&self.worn, path).is_none() {
            return Some(Blocked::NotPossible);
        }
        if !self.is_visible(at) {
            return Some(Blocked::CantSee);
        }
        if !self.in_reach(at) {
            return Some(Blocked::TooFar {
                reach: super::REACH,
            });
        }
        (!self.can_put_down_at(at)).then_some(Blocked::NotPossible)
    }

    /// Puts the carried item at `path` down on the floor at `at`, if
    /// nothing blocks it: at your feet that's an ordinary drop.
    pub(super) fn drop_onto(&mut self, path: ItemPath, at: Pos) -> Vec<Event> {
        if let Some(blocked) = self.drop_blocked(path, at) {
            return vec![Event::CannotStore(blocked)];
        }
        if at == self.player {
            return self.drop_item(path);
        }
        let item = item::take(&mut self.worn, path).expect("checked");
        let mut events = vec![Event::DroppedBeside {
            item: item.id(),
            at,
        }];
        self.floor_items.push(FloorItem { at, item });
        self.pass_time(DROP_SECONDS, &mut events);
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use crate::world::Command;

    /// A lit room, the player at (2, 1) in the test suit (two 1 L
    /// pockets) if `dressed`, a cabinet `c` to the west and a pile `s` to
    /// the east: a cutter and two scraps.
    ///
    /// ```text
    /// ###*###
    /// #c@s..#
    /// #.#.#.#
    /// #######
    /// ```
    fn room(dressed: bool) -> World {
        let rows = ["###*###", "#c@s..#", "#.#.#.#", "#######"];
        let wears = if dressed {
            r#"[ { "item": "suit" } ]"#
        } else {
            "[]"
        };
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "#": "wall", ".": "floor", "*": "lamp",
                    "c": {{ "structure": "floor", "furniture": "cabinet" }},
                    "s": {{ "structure": "floor",
                           "items": [ {{ "item": "cutter" }}, {{ "item": "scrap", "count": 2 }} ] }} }},
                 "player_wears": {wears},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 3)
    }

    const HERE: Pos = Pos::new(2, 1, 0);
    const EAST: Pos = Pos::new(3, 1, 0);
    const WEST: Pos = Pos::new(1, 1, 0);
    const SOUTH_EAST: Pos = Pos::new(3, 2, 0);
    const SOUTH_WEST: Pos = Pos::new(1, 2, 0);
    const FIRST: ItemPath = ItemPath {
        worn: 0,
        pocket: 0,
        index: 0,
    };

    /// The places around, as where each puts things and how many items
    /// are there.
    fn places(world: &World) -> Vec<(Place, usize)> {
        let nearby = world.nearby().into_iter();
        nearby.map(|n| (n.into, n.items.len())).collect()
    }

    #[test]
    fn nearby_lists_your_floor_then_the_floors_and_containers_around() {
        let world = room(true);
        assert_eq!(
            places(&world),
            [
                (Place::Floor(HERE), 0),
                (Place::Floor(EAST), 3),
                (Place::Floor(SOUTH_EAST), 0),
                (Place::Floor(SOUTH_WEST), 0),
                // Not its floor: the cabinet is in the way of that.
                (Place::Furniture(WEST), 0),
            ]
        );
        let pile = &world.nearby()[1].items;
        assert_eq!(pile[2].0, ItemAt::Floor(2));
    }

    #[test]
    fn taking_one_item_from_a_pile_leaves_the_rest() {
        let mut world = room(true);
        let scrap = world.floor_items()[2].item.id();
        let events = world.apply(Command::Take(ItemAt::Floor(2)));
        // Your first scrap gives you ideas, too.
        assert_eq!(events[0], Event::PickedUp(scrap));
        assert_eq!(world.seconds(), TAKE_SECONDS);
        assert_eq!(world.floor_items().len(), 2);
        assert_eq!(world.worn()[0].pockets[0].len(), 1);
    }

    #[test]
    fn with_no_room_the_item_stays_and_no_time_passes() {
        let mut world = room(false);
        let cutter = world.floor_items()[0].item.id();
        let events = world.apply(Command::Take(ItemAt::Floor(0)));
        assert_eq!(events, [Event::NoRoom(cutter)]);
        assert_eq!(world.take_blocked(ItemAt::Floor(0)), Some(Blocked::Full));
        assert_eq!((world.seconds(), world.floor_items().len()), (0, 3));
    }

    #[test]
    fn only_something_lying_or_inside_within_reach_can_be_taken() {
        let mut world = room(true);
        let nothing = [Event::CannotStore(Blocked::NotPossible)];
        for at in [
            ItemAt::Carried(FIRST),
            ItemAt::Floor(9),
            ItemAt::Inside { piece: 0, index: 0 },
            ItemAt::Inside { piece: 7, index: 0 },
        ] {
            assert_eq!(world.apply(Command::Take(at)), nothing, "{at:?}");
        }
        assert_eq!(world.remove_at(ItemAt::Carried(FIRST)), None);
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn an_item_put_in_a_container_comes_out_again() {
        let mut world = room(true);
        world.apply(Command::Take(ItemAt::Floor(1)));
        let into = Place::Furniture(WEST);
        world.apply(Command::Store { item: FIRST, into });
        let cabinet = world.furniture()[0].kind;
        let scrap = world.furniture()[0].contents[0].id();
        assert_eq!(world.nearby()[4].items.len(), 1);
        let events = world.apply(Command::Take(ItemAt::Inside { piece: 0, index: 0 }));
        assert_eq!(
            events,
            [Event::TookOut {
                item: scrap,
                from: cabinet
            }]
        );
        assert!(world.furniture()[0].contents.is_empty());
    }

    #[test]
    fn a_carried_item_can_be_put_down_beside_you_or_at_your_feet() {
        let mut world = room(true);
        world.apply(Command::Take(ItemAt::Floor(1)));
        world.apply(Command::Take(ItemAt::Floor(1)));
        let scrap = world.worn()[0].pockets[0][0].id();
        let beside = Command::Store {
            item: FIRST,
            into: Place::Floor(SOUTH_EAST),
        };
        let events = world.apply(beside);
        let at = SOUTH_EAST;
        assert_eq!(events, [Event::DroppedBeside { item: scrap, at }]);
        assert_eq!(world.seconds(), 2 * TAKE_SECONDS + DROP_SECONDS);
        assert_eq!(world.items_at(SOUTH_EAST).count(), 1);
        let here = Place::Floor(HERE);
        let events = world.apply(Command::Store {
            item: FIRST,
            into: here,
        });
        assert_eq!(events, [Event::Dropped(scrap)]);
        assert_eq!(world.items_at(HERE).count(), 1);
    }

    #[test]
    fn you_can_put_things_down_only_on_a_floor_you_can_see_and_reach() {
        let mut world = room(true);
        world.apply(Command::Take(ItemAt::Floor(0)));
        let far = Pos::new(5, 1, 0);
        for (at, blocked) in [
            (Pos::new(2, 0, 0), Blocked::NotPossible),
            (WEST, Blocked::NotPossible),
            (far, Blocked::TooFar { reach: 1 }),
            (Pos::new(2, 1, 4), Blocked::CantSee),
        ] {
            let store = Command::Store {
                item: FIRST,
                into: Place::Floor(at),
            };
            let events = world.apply(store);
            assert_eq!(events, [Event::CannotStore(blocked)], "{at:?}");
        }
        let missing = ItemPath { index: 5, ..FIRST };
        assert_eq!(
            world.drop_blocked(missing, HERE),
            Some(Blocked::NotPossible)
        );
        assert_eq!(world.seconds(), TAKE_SECONDS, "refusals take no time");
    }
}
