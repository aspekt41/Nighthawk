//! The ship's wiring with the shipped content (M3.2, decision D77): the
//! stasis bay comes wired, with a burnt-out run to its side room, and
//! cable and switches can be mended, laid, flipped and taken up.

mod common;

use nighthawk_sim::{CableState, Command, Event, Pos, World};

/// The side room's ceiling light, set into the wall above the workbench.
const SIDE_ROOM_LIGHT: Pos = Pos::new(3, 4, 0);
/// Where the run to it is burnt out, under the deck plating beside the
/// side room's wall.
const BURNT: [Pos; 2] = [Pos::new(7, 6, 0), Pos::new(7, 7, 0)];
/// The emergency light the generator feeds, in the passage wall.
const PASSAGE_LIGHT: Pos = Pos::new(33, 10, 0);

fn action(world: &World, id: &str) -> u16 {
    world.content().action_index(id).unwrap()
}

#[test]
fn the_stasis_bay_is_wired_and_the_run_to_the_side_room_is_burnt_out() {
    let world = common::start_world(1);
    let grid = world.power_grid();
    for p in BURNT {
        assert_eq!(world.cable_state(&grid, p), Some(CableState::Broken));
    }
    // The generator is blown, so its network is dead.
    assert_eq!(
        world.cable_state(&grid, PASSAGE_LIGHT),
        Some(CableState::Dead)
    );
    assert!(world.is_unpowered(PASSAGE_LIGHT));
    assert!(world.is_unpowered(SIDE_ROOM_LIGHT));
}

/// A lit workshop, its bulkheads wired as `wiring` draws: a running
/// generator `G` and an emergency light `l` in the top wall, and a
/// soldering iron (half charged), a screwdriver and 3 lengths of
/// insulated cable at the player's feet, picked up.
///
/// ```text
/// #E#G#l#
/// #..@..#
/// #######
/// ```
fn workshop(wiring: [&str; 2]) -> World {
    let rows = ["#E#G#l#", "#..@..#", "#######"];
    let json = format!(
        r##"{{ "id": "w", "name": "W", "player_wears": [ {{ "item": "jumpsuit" }} ],
             "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                          "G": "emergency_generator", "l": "circuit_light",
                          "@": {{ "structure": "deck_plating", "items": [
                              {{ "item": "soldering_iron", "charge_percent": 50 }},
                              {{ "item": "screwdriver" }},
                              {{ "item": "insulated_cable", "count": 3 }} ] }} }},
             "wiring_legend": {{ "=": "cable", "%": "burnt_cable", "/": "switch_on" }},
             "decks": [ {{ "rows": {rows:?}, "wiring": {wiring:?} }} ] }}"##
    );
    let mut world = World::new(common::parse(&json), 1);
    let here = world.player();
    let pick_up = action(&world, "pick_up");
    world.apply(Command::Interact {
        at: here,
        action: pick_up,
    });
    world
}

const LIGHT: Pos = Pos::new(5, 0, 0);

#[test]
fn mending_a_burnt_cable_with_a_soldering_iron_brings_the_light_on() {
    let mut world = workshop(["   =%=", ""]);
    assert!(world.is_unpowered(LIGHT));
    let burnt = Pos::new(4, 0, 0);
    let repair = action(&world, "repair");
    let events = world.apply(Command::Interact {
        at: burnt,
        action: repair,
    });
    assert!(
        events.contains(&Event::Rewired {
            at: burnt,
            action: repair,
            was: world.content().cable_index("burnt_cable").unwrap()
        }),
        "{events:?}"
    );
    assert!(events.contains(&Event::Powered { lights: 1 }));
    assert!(!world.is_unpowered(LIGHT));
    let kind = world.map().cable_at(burnt);
    assert_eq!(kind, world.content().cable_index("cable"));
}

#[test]
fn a_switch_cuts_the_light_off_and_back_on() {
    let mut world = workshop(["   = =", "   =/="]);
    assert!(!world.is_unpowered(LIGHT));
    let switch = Pos::new(4, 1, 0);
    let flip = action(&world, "flip");
    let events = world.apply(Command::Interact {
        at: switch,
        action: flip,
    });
    assert!(events.contains(&Event::PoweredDown {
        lights: 1,
        short: false
    }));
    assert!(world.is_unpowered(LIGHT));
    let events = world.apply(Command::Interact {
        at: switch,
        action: flip,
    });
    assert!(events.contains(&Event::Powered { lights: 1 }));
}

/// The number of the shipped construction `id`.
fn construction(world: &World, id: &str) -> u16 {
    let list = world.content().constructions().iter();
    let number = list.zip(0..).find(|(c, _)| c.id == id).map(|(_, n)| n);
    number.expect("a shipped construction")
}

#[test]
fn cable_laid_through_a_wall_joins_the_light_and_taking_it_up_gives_it_back() {
    let mut world = workshop(["   = =", ""]);
    let gap = Pos::new(4, 0, 0);
    let cable = construction(&world, "cable");
    assert!(world.known_constructions().contains(&cable));
    let events = world.apply(Command::Build {
        construction: cable,
        at: gap,
    });
    assert!(events.contains(&Event::Powered { lights: 1 }), "{events:?}");
    assert!(!world.is_unpowered(LIGHT));
    // A second cable there is refused: one per tile.
    assert!(world.build_blocked_at(cable, gap).is_some());
    let dismantle = action(&world, "dismantle");
    let events = world.apply(Command::Interact {
        at: gap,
        action: dismantle,
    });
    assert!(events.contains(&Event::PoweredDown {
        lights: 1,
        short: false
    }));
    assert_eq!(world.map().cable_at(gap), None);
    assert!(events.iter().any(|e| matches!(e, Event::Fell(_))));
}

/// A dark room with a running generator `G` in its top wall and cable
/// run along that wall, and at the player's feet what a wall light takes:
/// a soldering iron, a screwdriver, a glass lens, two lengths of wire and
/// two fasteners, picked up.
///
/// ```text
/// #G###
/// #.@.#
/// #####
/// ```
fn dark_room() -> World {
    let rows = ["#G###", "#.@.#", "#####"];
    let json = format!(
        r##"{{ "id": "d", "name": "D", "player_wears": [ {{ "item": "jumpsuit" }} ],
             "legend": {{ "#": "bulkhead", ".": "deck_plating", "G": "emergency_generator",
                          "@": {{ "structure": "deck_plating", "items": [
                              {{ "item": "soldering_iron", "charge_percent": 50 }},
                              {{ "item": "screwdriver" }},
                              {{ "item": "glass_lens" }},
                              {{ "item": "wire", "count": 2 }},
                              {{ "item": "fasteners", "count": 2 }} ] }} }},
             "wiring_legend": {{ "=": "cable" }},
             "decks": [ {{ "rows": {rows:?}, "wiring": [" ===", ""] }} ] }}"##
    );
    let mut world = World::new(common::parse(&json), 1);
    let here = world.player();
    let pick_up = action(&world, "pick_up");
    world.apply(Command::Interact {
        at: here,
        action: pick_up,
    });
    world
}

#[test]
fn a_wall_light_built_into_a_wired_bulkhead_lights_up_and_comes_out_again() {
    let mut world = dark_room();
    let wall = Pos::new(2, 0, 0);
    let light = construction(&world, "wall_light");
    assert!(world.known_constructions().contains(&light));
    assert_eq!(world.build_blocked_at(light, wall), None);
    // Not on the floor: only into a bulkhead.
    assert!(world.build_blocked_at(light, Pos::new(1, 1, 0)).is_some());
    let events = world.apply(Command::Build {
        construction: light,
        at: wall,
    });
    assert!(events.contains(&Event::Powered { lights: 1 }), "{events:?}");
    assert_eq!(world.structure_at(wall).unwrap().id, "wall_light");
    assert!(!world.is_unpowered(wall));
    assert!(!world.map().get(wall).unwrap().holds_air(), "still a wall");
    let dismantle = action(&world, "dismantle");
    let events = world.apply(Command::Interact {
        at: wall,
        action: dismantle,
    });
    assert!(
        events.iter().any(|e| matches!(e, Event::Fell(_))),
        "{events:?}"
    );
    assert_eq!(world.structure_at(wall).unwrap().id, "bulkhead");
}
