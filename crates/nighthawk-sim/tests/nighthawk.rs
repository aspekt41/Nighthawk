//! The big ship, the Nighthawk (M4.4), played from a fresh start: its
//! decks are the agreed size, and its opening, the generator rescue,
//! works as it does on the starting ship (D64, D67): take the gear, put
//! on the rescue suit, cycle the airlock, cross the venting passage, fit
//! the fuse, and the emergency circuit lights up the stasis bay.

mod common;

use nighthawk_sim::{Command, Dir, Dress, Event, Pos, World};

const GEAR_LOCKER: Pos = Pos::new(12, 8, 0);
const EMERGENCY_LOCKER: Pos = Pos::new(46, 9, 0);
const INNER_DOOR: Pos = Pos::new(48, 10, 0);
const OUTER_DOOR: Pos = Pos::new(51, 10, 0);
const GENERATOR: Pos = Pos::new(62, 3, 0);
const READOUT: Pos = Pos::new(30, 10, 0);
const STASIS_TERMINAL: Pos = Pos::new(47, 4, 0);

/// A new game on the Nighthawk. `start_world` is the starting ship.
fn nighthawk() -> World {
    let path = common::data_dir().join("maps/nighthawk.json");
    let text = std::fs::read_to_string(path).expect("the Nighthawk is readable");
    World::new(common::parse(&text), 1)
}

fn walk(world: &mut World, dirs: &[Dir]) {
    for &dir in dirs {
        world.apply(Command::Move(dir));
    }
}

fn interact(world: &mut World, at: Pos, id: &str) -> Vec<Event> {
    let action = world.content().action_index(id).unwrap();
    world.apply(Command::Interact { at, action })
}

#[test]
fn the_nighthawk_has_five_decks_of_64_by_32_and_differs_from_the_starting_ship() {
    let world = nighthawk();
    let map = world.map();
    assert_eq!((map.width(), map.height(), map.depth()), (64, 32, 5));
    assert_eq!(world.area_name(), "Stasis and medical deck");
    let small = common::start_world(1);
    assert!(small.map().width() < map.width());
    let pieces = world.furniture().len();
    assert!(pieces > 800, "a dense ship: {pieces} pieces of furniture");
}

/// From the start: the gear locker, then across the bay and through its
/// east door to the emergency locker by the airlock, and the suit on.
fn suit_up(world: &mut World) {
    use Dir::{East, North, NorthEast, South, West};
    walk(world, &[West; 14]);
    walk(world, &[North; 3]);
    interact(world, GEAR_LOCKER, "take_out");
    walk(world, &[South; 3]);
    walk(world, &[East; 24]);
    walk(world, &[North]);
    walk(world, &[NorthEast, NorthEast]); // the first opens the bay's door
    walk(world, &[East; 8]);
    assert_eq!(world.player(), Pos::new(46, 10, 0));
    interact(world, EMERGENCY_LOCKER, "take_out");
    let suit = world.item_type_index("rescue_suit").unwrap();
    let at = world
        .wearables_at_hand()
        .into_iter()
        .find(|(_, item)| item.kind == suit)
        .map(|(at, _)| at)
        .expect("the suit is in the emergency locker");
    world.apply(Command::Dress(Dress::PutOn(at)));
    assert_eq!(world.suit_o2(), Some((8000, 8000)), "a full canister");
}

/// Through the airlock, shutting the inner door behind you, then over the
/// venting passage and up into the generator room.
fn cross_to_the_generator(world: &mut World) {
    use Dir::{East, North, NorthEast};
    walk(world, &[East; 4]); // the second opens the inner door
    interact(world, INNER_DOOR, "close");
    walk(world, &[East; 3]); // the second opens the outer door
    assert_eq!(
        world.map().get(OUTER_DOOR).map(|t| t.is_walkable()),
        Some(true)
    );
    walk(world, &[East; 6]);
    walk(world, &[NorthEast, North, North]);
    walk(world, &[NorthEast; 4]);
    assert_eq!(world.player(), Pos::new(61, 4, 0), "diagonally beside it");
}

#[test]
fn in_the_rescue_suit_you_reach_the_generator_and_the_fuse_lights_the_bay() {
    let mut world = nighthawk();
    assert!(world.is_unpowered(READOUT), "a fault at the start");
    suit_up(&mut world);
    cross_to_the_generator(&mut world);
    assert!(
        world.map().survey().is_venting(world.player()),
        "the generator room vents with the passage"
    );
    let events = interact(&mut world, GENERATOR, "repair");
    assert!(
        events.iter().any(|e| matches!(e, Event::Powered { .. })),
        "{events:?}"
    );
    for (at, what) in [
        (READOUT, "the readout"),
        (STASIS_TERMINAL, "stasis control"),
    ] {
        assert!(!world.is_unpowered(at), "{what} has power");
    }
    assert!(
        world.is_lit(Pos::new(20, 9, 0)),
        "the circuit lights are on"
    );
    assert_eq!(world.breath(), nighthawk_sim::BREATH_FULL, "the suit held");
}
