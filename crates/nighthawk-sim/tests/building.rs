//! Building with the shipped content (M3.1, decision D75): a partition
//! wall that holds air and comes down again, and a locker that holds
//! things.

mod common;

use nighthawk_sim::{Blocked, Command, Event, Place, Pos, World};

/// The number of the shipped construction `id`.
fn construction(world: &World, id: &str) -> u16 {
    let list = world.content().constructions().iter();
    let number = list.zip(0..).find(|(c, _)| c.id == id).map(|(_, n)| n);
    number.unwrap_or_else(|| panic!("no construction {id}"))
}

/// A lit workshop with the player in a jumpsuit, and everything a
/// partition wall and a locker take lying beside them, to pick up: a
/// wrench, 5 metal plates, 2 pipes and 8 fasteners.
///
/// ```text
/// ##*###
/// #.@t.#
/// #....#
/// ######
/// ```
fn workshop() -> World {
    let rows = ["##*###", "#.@t.#", "#....#", "######"];
    let json = format!(
        r##"{{ "id": "workshop", "name": "Workshop", "player_wears": [ {{ "item": "jumpsuit" }} ],
             "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                         "*": "emergency_light",
                         "t": {{ "structure": "deck_plating", "items": [
                             {{ "item": "wrench" }}, {{ "item": "metal_plate", "count": 5 }},
                             {{ "item": "metal_pipe", "count": 2 }},
                             {{ "item": "fasteners", "count": 8 }} ] }} }},
             "decks": [ {{ "name": "Workshop", "rows": {rows:?} }} ] }}"##
    );
    World::new(common::parse(&json), 1)
}

const PILE: Pos = Pos::new(3, 1, 0);
const WEST: Pos = Pos::new(1, 1, 0);
const SOUTH: Pos = Pos::new(2, 2, 0);

/// Picks up everything on the pile east of the player.
fn pick_up_all(world: &mut World) -> Vec<Event> {
    let action = world.content().action_index("pick_up").unwrap();
    world.apply(Command::Interact { at: PILE, action })
}

#[test]
fn at_the_start_of_the_game_you_know_nothing_to_build() {
    let world = common::start_world(1);
    assert!(world.known_constructions().is_empty());
}

#[test]
fn picking_up_plates_and_fasteners_gives_ideas_for_building() {
    let mut world = workshop();
    let events = pick_up_all(&mut world);
    let ideas: usize = events
        .iter()
        .filter_map(|e| match e {
            Event::InspiredToBuild { builds, .. } => Some(*builds),
            _ => None,
        })
        .sum();
    // Plates, pipe and fasteners: everything that uses any of them is
    // known (D82), the partition wall and the locker among them, though
    // the doors and the workbench want more besides.
    let known = world.known_constructions();
    assert_eq!(ideas, known.len(), "{events:?}");
    let ids: Vec<&str> = known
        .iter()
        .map(|&n| world.content().constructions()[usize::from(n)].id.as_str())
        .collect();
    for id in ["partition_wall", "locker", "door", "workbench"] {
        assert!(ids.contains(&id), "{id} in {ids:?}");
    }
    let door = construction(&world, "door");
    assert!(
        world.build_blocked(door).is_some(),
        "known, not yet buildable"
    );
}

#[test]
fn a_partition_wall_holds_air_and_a_wrench_takes_it_down_again() {
    let mut world = workshop();
    pick_up_all(&mut world);
    let wall = construction(&world, "partition_wall");
    assert_eq!(world.build_blocked_at(wall, WEST), None);
    let start = world.seconds();
    let events = world.apply(Command::Build {
        construction: wall,
        at: WEST,
    });
    assert!(events.contains(&Event::Built {
        construction: wall,
        at: WEST
    }));
    assert_eq!(world.seconds() - start, 1200, "20 minutes");
    assert_eq!(world.structure_at(WEST).unwrap().id, "partition_wall");
    assert!(!world.map().get(WEST).unwrap().holds_air(), "solid");
    // Dismantling it with the wrench gives most of it back.
    let dismantle = world.content().action_index("dismantle").unwrap();
    let events = world.apply(Command::Interact {
        at: WEST,
        action: dismantle,
    });
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Transformed { at, .. } if *at == WEST)),
        "{events:?}"
    );
    assert_eq!(world.structure_at(WEST).unwrap().id, "deck_plating");
    let fell = events
        .iter()
        .filter(|e| matches!(e, Event::Fell(_)))
        .count();
    assert!(
        (6..=8).contains(&fell),
        "2 plates, 2 pipes, 2 to 4 fasteners"
    );
}

#[test]
fn a_built_locker_holds_things_like_any_other() {
    let mut world = workshop();
    pick_up_all(&mut world);
    let locker = construction(&world, "locker");
    let events = world.apply(Command::Build {
        construction: locker,
        at: SOUTH,
    });
    assert!(events.contains(&Event::Built {
        construction: locker,
        at: SOUTH
    }));
    assert_eq!(world.containers_in_reach(), [SOUTH]);
    // Building another there is refused: the locker is in the way.
    assert_eq!(
        world.build_blocked_at(locker, SOUTH),
        Some(Blocked::Occupied)
    );
    let (path, _) = world.carried()[0];
    let events = world.apply(Command::Store {
        item: path,
        into: Place::Furniture(SOUTH),
    });
    assert!(
        events.iter().any(|e| matches!(e, Event::Stored { .. })),
        "{events:?}"
    );
    assert_eq!(world.furniture_at(SOUTH).unwrap().contents.len(), 1);
}
