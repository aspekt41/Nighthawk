//! The same game, faster (M4.3, decision D90): scripted games on the
//! benchmark ship and today's ship must give exactly what they gave before
//! the sim was made faster: every event of every command, and the state
//! hash after each one.
//!
//! The stored fingerprints were recorded with the plain code from before
//! M4.3 (the code `src/map/reference.rs` keeps for the unit tests). The
//! scripts open and shut doors, take up and lay cable (so the power grid
//! changes), let a cable and a light wear out and break and mend the
//! cable, pick things up, and save and load partway, which must change
//! nothing. If a speed-up makes this fail, it changed the game: find out
//! why. Don't update the fingerprints unless the rules changed on purpose,
//! and then the golden hash in `determinism.rs` moves too. They were last
//! taken for D96 (heat in walls and floors), which changed every state
//! hash but no event: the scripts' events alone fingerprint the same as
//! before it.

mod bench_ship;
mod common;

use nighthawk_sim::{Command, Dir, Event, Pos, World, load_from_str, save_to_string};

/// The stored fingerprints. See above before changing them.
const EXPECTED_BENCH: u64 = 0xc479_0973_7df9_262b;
const EXPECTED_TODAY: u64 = 0x349b_d89a_db19_198d;
const EXPECTED_WORN: u64 = 0x4c7b_c3b9_7f35_19e3;

/// One step of a script.
#[derive(Clone, Copy)]
enum Step {
    Do(Command),
    /// The action with this id on the tile `dir` from the player (or
    /// under them, with `None`).
    Act(&'static str, Option<Dir>),
    /// Build the construction with this id on the tile `dir` from the
    /// player.
    Build(&'static str, Dir),
    /// Save the game and load it back.
    Reload,
}

/// Plays `steps` and returns a fingerprint of everything that happened:
/// each command's events and the state hash after it, folded together.
fn fingerprint(world: &mut World, steps: &[Step]) -> u64 {
    let mut print = Fnv::default();
    for &step in steps {
        let events = play(world, step);
        // What the map keeps must be what a fresh working-out gives.
        world.check_kept().expect("nothing kept has gone stale");
        print.add(format!("{events:?}").as_bytes());
        print.add(&world.state_hash().to_le_bytes());
    }
    print.0
}

fn play(world: &mut World, step: Step) -> Vec<Event> {
    let beside = |world: &World, dir: Option<Dir>| -> Pos {
        dir.map_or(world.player(), |d| world.player().step(d))
    };
    let command = match step {
        Step::Do(command) => command,
        Step::Act(id, dir) => Command::Interact {
            at: beside(world, dir),
            action: world.content().action_index(id).expect("a shipped action"),
        },
        Step::Build(id, dir) => Command::Build {
            construction: construction(world, id),
            at: beside(world, Some(dir)),
        },
        Step::Reload => {
            *world = load_from_str(&save_to_string(world)).expect("a save loads");
            return Vec::new();
        }
    };
    world.apply(command)
}

fn construction(world: &World, id: &str) -> u16 {
    let list = world.content().constructions();
    let number = list
        .iter()
        .position(|c| c.id == id)
        .expect("a construction");
    u16::try_from(number).expect("few constructions")
}

/// The FNV-1a hash, to fold a game's events and hashes into one number.
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn add(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// `n` waits.
fn waits(n: usize) -> Vec<Step> {
    vec![Step::Do(Command::Wait); n]
}

/// The benchmark ship, with a screwdriver and two lengths of cable at the
/// player's feet in the bunk room.
fn bench_world() -> World {
    let json = bench_ship::json().replace(
        r#""@": "deck_plating""#,
        r#""@": { "structure": "deck_plating", "items": [
                { "item": "screwdriver" }, { "item": "insulated_cable", "count": 2 } ] }"#,
    );
    World::new(common::parse(&json), 3)
}

/// In the bunk room: pick up the tools, walk to the east door, open it
/// (the bunk room's air joins the room beyond) and shut it again, take up
/// the cable beside you (cutting a light off), save and load, lay the
/// cable back, and wait.
fn bench_script() -> Vec<Step> {
    let east = Step::Do(Command::Move(Dir::East));
    let mut steps = vec![Step::Act("pick_up", None)];
    steps.extend(waits(4));
    steps.extend([east, east, Step::Act("open", Some(Dir::East))]);
    steps.extend(waits(6));
    steps.push(Step::Act("close", Some(Dir::East)));
    steps.extend(waits(2));
    steps.push(Step::Act("dismantle", Some(Dir::North)));
    steps.extend(waits(4));
    steps.push(Step::Reload);
    steps.extend(waits(4));
    steps.push(Step::Build("cable", Dir::North));
    steps.extend(waits(8));
    steps
}

/// Where, on the benchmark ship, a cable and a light start nearly worn
/// out: the cable in the bunk room's east wall run, north of where the
/// player stops by the east door, and a light in its west wall.
const WORN_CABLE: Pos = Pos::new(34, 9, 0);
const WORN_LIGHT: Pos = Pos::new(28, 12, 0);

/// The benchmark ship, with a soldering iron and two lengths of cable at
/// the player's feet, and the cable and light above all but worn out (at
/// 1 in a billion), so they break in the first second power flows through
/// them. Conditions are set through the save, the only way in from
/// outside the sim.
fn worn_world() -> World {
    let json = bench_ship::json().replace(
        r#""@": "deck_plating""#,
        r#""@": { "structure": "deck_plating", "items": [
                { "item": "soldering_iron", "charge_percent": 100 },
                { "item": "insulated_cable", "count": 2 } ] }"#,
    );
    let world = World::new(common::parse(&json), 5);
    let mut save: serde_json::Value = serde_json::from_str(&save_to_string(&world)).unwrap();
    let index = |p: Pos| usize::try_from(p.x + p.y * 64 + p.z * 64 * 32).unwrap();
    let map = &mut save["world"]["map"];
    map["cable_condition"][index(WORN_CABLE)] = 1.into();
    map["condition"][index(WORN_LIGHT)] = 1.into();
    load_from_str(&save.to_string()).expect("the edited save loads")
}

/// In the bunk room: pick up the tools and wait (the cable and the light
/// break, and what they fed goes dark), walk to the east door and mend
/// the broken cable to the north (power comes back), save and load, and
/// wait.
fn worn_script() -> Vec<Step> {
    let east = Step::Do(Command::Move(Dir::East));
    let mut steps = vec![Step::Act("pick_up", None)];
    steps.extend(waits(3));
    steps.extend([east, east, Step::Act("maintain", Some(Dir::North))]);
    steps.extend(waits(4));
    steps.push(Step::Reload);
    steps.extend(waits(4));
    steps
}

/// On today's ship: wait, walk to the west door of the stasis bay, open
/// it and shut it, and wait.
fn today_script() -> Vec<Step> {
    let west = Step::Do(Command::Move(Dir::West));
    let mut steps = waits(10);
    steps.extend([west, west, west, Step::Act("open", Some(Dir::West))]);
    steps.extend(waits(10));
    steps.push(Step::Act("close", Some(Dir::West)));
    steps.push(Step::Reload);
    steps.extend(waits(20));
    steps
}

#[test]
fn the_benchmark_ship_plays_exactly_as_before() {
    let mut world = bench_world();
    let print = fingerprint(&mut world, &bench_script());
    assert_eq!(
        print,
        EXPECTED_BENCH,
        "the benchmark ship played differently: {print:#018x} after {} s",
        world.seconds()
    );
}

#[test]
fn todays_ship_plays_exactly_as_before() {
    let mut world = common::start_world(11);
    let print = fingerprint(&mut world, &today_script());
    assert_eq!(
        print,
        EXPECTED_TODAY,
        "today's ship played differently: {print:#018x} after {} s",
        world.seconds()
    );
}

#[test]
fn things_breaking_and_being_mended_play_exactly_as_before() {
    let mut world = worn_world();
    let print = fingerprint(&mut world, &worn_script());
    assert_eq!(
        print,
        EXPECTED_WORN,
        "the worn ship played differently: {print:#018x} after {} s",
        world.seconds()
    );
}

#[test]
fn the_worn_script_breaks_things_and_mends_one() {
    let mut world = worn_world();
    let events: Vec<Event> = worn_script()
        .into_iter()
        .flat_map(|step| play(&mut world, step))
        .collect();
    let count = |want: fn(&Event) -> bool| events.iter().filter(|e| want(e)).count();
    assert_eq!(
        count(|e| matches!(e, Event::BrokeDown { .. })),
        2,
        "{events:?}"
    );
    assert_eq!(
        count(|e| matches!(e, Event::Maintained { .. })),
        1,
        "{events:?}"
    );
    assert!(
        count(|e| matches!(e, Event::PoweredDown { .. })) > 0,
        "{events:?}"
    );
    assert!(
        count(|e| matches!(e, Event::Powered { .. })) > 0,
        "{events:?}"
    );
    assert_eq!(
        count(|e| matches!(e, Event::Unable { .. })),
        0,
        "{events:?}"
    );
}

#[test]
fn the_scripts_really_change_the_ship() {
    // The fingerprints mean something only if the scripts do what they
    // say: the doors open, the cable comes up and goes back down.
    let mut world = bench_world();
    let events: Vec<Event> = bench_script()
        .into_iter()
        .flat_map(|step| play(&mut world, step))
        .collect();
    let has = |want: fn(&Event) -> bool| events.iter().any(want);
    assert!(
        has(|e| matches!(e, Event::PoweredDown { .. })),
        "{events:?}"
    );
    assert!(has(|e| matches!(e, Event::Powered { .. })), "{events:?}");
    assert!(has(|e| matches!(e, Event::Built { .. })), "{events:?}");
    let doors = events
        .iter()
        .filter(|e| matches!(e, Event::Transformed { .. }));
    assert_eq!(doors.count(), 2, "opened and shut: {events:?}");
    assert!(!has(|e| matches!(e, Event::Unable { .. })), "{events:?}");
    let mut today = common::start_world(11);
    let opened = today_script().into_iter().any(|step| {
        let events = play(&mut today, step);
        events
            .iter()
            .any(|e| matches!(e, Event::Transformed { .. }))
    });
    assert!(opened);
}
