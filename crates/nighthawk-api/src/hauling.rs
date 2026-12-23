//! Moving things between your pockets and what's around you (decision
//! D81): what's in each pocket, what each place is called, and the order
//! to move a stack in.

use nighthawk_sim::{Item, ItemPath, Place, World};

use crate::describe::{self, stacks, way_to};
use crate::text;

/// Each of your pockets, as its worn item's number and the pocket's,
/// with the stacks in it.
pub type Pocket = ((usize, usize), Vec<Vec<ItemPath>>);

pub fn pockets(world: &World) -> Vec<Pocket> {
    let mut found = Vec::new();
    for (worn, wearing) in world.worn().iter().enumerate() {
        for (pocket, held) in wearing.pockets.iter().enumerate() {
            let items: Vec<_> = (0..held.len())
                .map(|index| ItemPath {
                    worn,
                    pocket,
                    index,
                })
                .zip(held)
                .collect();
            found.push(((worn, pocket), stacks(&items)));
        }
    }
    found
}

/// The last item of `stack`, or all of it from the last, with `all`.
pub fn last_first<T: Copy>(stack: &[T], all: bool) -> impl Iterator<Item = T> + '_ {
    let take = if all { stack.len() } else { 1 };
    stack.iter().rev().take(take).copied()
}

/// A place's heading: "Here", "North", or a container and its way,
/// "Locker, west".
pub fn place_name(world: &World, place: Place) -> String {
    match place {
        Place::Furniture(p) => {
            let kind = world.furniture_kind_at(p);
            let name = kind.map_or("container", |k| k.name.as_str());
            match way_to(world, p) {
                "here" => format!("{} here", describe::capitalised(name)),
                way => format!("{}, {way}", describe::capitalised(name)),
            }
        }
        Place::Floor(p) => describe::capitalised(way_to(world, p)),
        // `World::nearby` lists only floors and containers.
        Place::Pocket { .. } => String::new(),
    }
}

/// A stack in words: "scrap (steel)", or "3× scrap (steel)".
pub fn stack_name(world: &World, item: &Item, count: usize) -> String {
    let name = text::item_name(world, item.id());
    match count {
        1 => name,
        n => format!("{n}× {name}"),
    }
}

/// Where things put in `place` go, in words: "the floor here", "the
/// floor north", "the locker, west".
pub fn destination(world: &World, place: Place) -> String {
    match place {
        Place::Floor(p) => format!("the floor {}", way_to(world, p)),
        _ => format!("the {}", place_name(world, place).to_lowercase()),
    }
}
