//! Random play, for checking that two versions of the sim play the same
//! game (D90): the harness behind `agent-tools/compare.py`.
//!
//! ```sh
//! cargo run --release -p nighthawk-sim --example fuzz_play -- bench 7 500 wear
//! ```
//!
//! Arguments: the ship (`bench`, the benchmark ship in `tests/bench_ship`,
//! or `today`, `data/maps/aft_ring.json`), a seed, how many commands to
//! play, and optionally `wear` and `bare`. Both ships start with a kit of
//! tools, cable and parts at the player's feet, so building, cutting,
//! wiring and maintaining can all happen; `bare` leaves it out, for the
//! real start. With `wear`, every structure's and cable's condition
//! starts at random (some broken, some nearly so), so things break and
//! are mended as it plays, and the player starts tired enough to sleep.
//!
//! Each command is chosen at random from a fixed mix (walking, waiting,
//! any action the interact menu allows, building, climbing, crafting,
//! sleeping), and now and then the game is saved and loaded again,
//! sometimes with the player moved to a random tile through the save.
//! After each command it prints one line: the step, the command, the
//! clock, and hashes of its events, of the world's state and of the whole
//! save, then the start of the events themselves.
//!
//! Two builds given the same arguments must print exactly the same lines.
//! `compare.py` builds an older commit and the working tree with this same
//! file and compares them line by line. A line starting `STALE` means what
//! the map keeps has gone out of date (`World::check_kept`): always a bug.
//!
//! Its randomness is its own small generator, not the sim's `GameRng`, so
//! a change to the sim's random streams doesn't change which commands are
//! played. It's an example, not part of the sim, so it may read files.

#[path = "../tests/bench_ship/mod.rs"]
mod bench_ship;
#[path = "../tests/common/mod.rs"]
mod common;

use nighthawk_sim::{
    Command, Dir, Pos, Vertical, World, load_from_str, options_at, save_to_string,
};
use serde_json::{Value, json};

/// A tiny random number generator (xorshift64): plenty for choosing
/// commands, and the same on every machine.
struct Rng(u64);

impl Rng {
    /// Starts from `seed`. The state must never be 0 (xorshift would stay
    /// at 0), hence the `| 1`.
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number from 0 up to (not including) `n`, which must be above 0.
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// One of `items` at random, or `None` if there are none.
    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        let n = u64::try_from(items.len()).ok().filter(|&n| n > 0)?;
        items.get(usize::try_from(self.below(n)).ok()?).copied()
    }
}

/// The FNV-1a hash of some bytes, to print a long thing as one number.
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// What lies at the player's feet at the start: enough to build, cut,
/// weld, wire, solder and mend with.
const KIT: &str = r#"{ "structure": "deck_plating", "items": [
    { "item": "screwdriver" }, { "item": "wrench" }, { "item": "pry_bar" },
    { "item": "makeshift_hammer" }, { "item": "insulated_cable", "count": 6 },
    { "item": "basic_laser_cutter", "charge_percent": 100 },
    { "item": "welding_torch", "charge_percent": 100 },
    { "item": "soldering_iron", "charge_percent": 100 },
    { "item": "scrap", "count": 10 }, { "item": "metal_plate", "count": 6 },
    { "item": "fasteners", "count": 8 }, { "item": "hull_patch_kit", "count": 2 },
    { "item": "glass_lens", "count": 3 }, { "item": "wire", "count": 4 },
    { "item": "sealant_tape", "count": 3 }, { "item": "circuit_board", "count": 2 },
    { "item": "fuse", "count": 3 } ] }"#;

/// The ship named `ship`, with the kit on the player's start tile, or
/// without it if `bare`.
fn world(ship: &str, seed: u64, bare: bool) -> World {
    if bare && ship == "today" {
        return common::start_world(seed);
    }
    let json = match ship {
        "bench" => bench_ship::json(),
        "today" => std::fs::read_to_string(common::data_dir().join("maps/aft_ring.json"))
            .expect("the starting map is readable"),
        other => panic!("no ship {other:?}: use bench or today"),
    };
    let kit = if bare { "\"deck_plating\"" } else { KIT };
    let json = json.replacen(r#""@": "deck_plating""#, &format!(r#""@": {kit}"#), 1);
    World::new(common::parse(&json), seed)
}

/// `world` with every structure's and cable's condition set at random
/// (new, broken, or worn nearly to nothing) and the player tired enough
/// to sleep. A save is the only way into a world's state from outside the
/// sim, so it's done by editing one.
fn worn(world: &World, rng: &mut Rng) -> World {
    let mut save: Value = serde_json::from_str(&save_to_string(world)).expect("a save is JSON");
    let state = &mut save["world"];
    for key in ["condition", "cable_condition"] {
        if let Some(conditions) = state["map"][key].as_array_mut() {
            for c in conditions {
                *c = json!(match rng.below(4) {
                    0 => 1_000_000_000,
                    1 => 0,
                    _ => rng.below(3_000_000),
                });
            }
        }
    }
    state["sleep_pressure"] = json!(20_000);
    load_from_str(&save.to_string()).expect("the edited save loads")
}

/// Saves and loads the game, and half the time moves the player to a
/// random open tile on the way, through the save. A save that won't load
/// (the game let the world get into a state its own check refuses) is
/// reported, and play goes on from where it was.
fn reload(world: &mut World, rng: &mut Rng) -> String {
    let mut save: Value = serde_json::from_str(&save_to_string(world)).expect("a save is JSON");
    if rng.below(2) == 0 {
        let open: Vec<Pos> = world
            .map()
            .positions()
            .filter(|&p| world.map().get(p).is_some_and(|t| t.is_walkable()))
            .filter(|&p| world.furniture_kind_at(p).is_none())
            .collect();
        if let Some(p) = rng.pick(&open) {
            save["world"]["player"] = json!({ "x": p.x, "y": p.y, "z": p.z });
        }
    }
    match load_from_str(&save.to_string()) {
        Ok(loaded) => {
            *world = loaded;
            "reloaded".into()
        }
        Err(e) => format!("RELOAD FAILED: {e}"),
    }
}

const DIRS: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

/// A way to choose a random command.
type Choose = fn(&World, &mut Rng) -> Command;

/// The mix of commands: each way of choosing one, and its chances in 100
/// (the rest, 3 in 100, is saving and loading).
const MIX: [(u64, Choose); 7] = [
    (30, walk),
    (12, |_, _| Command::Wait),
    (33, interact),
    (13, build),
    (4, climb),
    (2, |_, _| Command::Sleep),
    (3, craft),
];

fn walk(_: &World, rng: &mut Rng) -> Command {
    Command::Move(rng.pick(&DIRS).expect("four directions"))
}

/// Any action the interact menu allows on the player's tile or one beside
/// it, chosen at random; a wait if there's none.
fn interact(world: &World, rng: &mut Rng) -> Command {
    let here = world.player();
    let at = rng.pick(&DIRS).map_or(here, |d| here.step(d));
    let at = if rng.below(5) == 0 { here } else { at };
    let allowed: Vec<u16> = options_at(world, at)
        .into_iter()
        .filter(|o| o.blocked.is_none())
        .map(|o| o.action)
        .collect();
    match rng.pick(&allowed) {
        Some(action) => Command::Interact { at, action },
        None => Command::Wait,
    }
}

/// Any construction on a tile beside the player (often refused: that's
/// worth playing too).
fn build(world: &World, rng: &mut Rng) -> Command {
    let count = world.content().constructions().len() as u64;
    let construction = u16::try_from(rng.below(count.max(1))).unwrap_or(0);
    let at = world
        .player()
        .step(rng.pick(&DIRS).expect("four directions"));
    Command::Build { construction, at }
}

fn climb(_: &World, rng: &mut Rng) -> Command {
    Command::Climb(rng.pick(&[Vertical::Up, Vertical::Down]).expect("two ways"))
}

fn craft(world: &World, rng: &mut Rng) -> Command {
    let count = world.content().crafts().len() as u64;
    Command::Craft(u16::try_from(rng.below(count.max(1))).unwrap_or(0))
}

/// The next command: waking up if out cold, else one from the mix (or a
/// reload, after which the command is a wait). Also says what a reload
/// did, if there was one.
fn next_command(world: &mut World, rng: &mut Rng) -> (Command, Option<String>) {
    if !world.is_conscious() {
        return (Command::WakeUp, None);
    }
    let mut roll = rng.below(100);
    for (chances, choose) in MIX {
        if roll < chances {
            return (choose(world, rng), None);
        }
        roll -= chances;
    }
    (Command::Wait, Some(reload(world, rng)))
}

/// What's stale in what the map keeps, if anything (D90). `compare.py`
/// takes out the line marked "new only" when it builds a version of the
/// sim from before `check_kept` existed.
fn stale(world: &World) -> Option<String> {
    let checked: Result<(), String> = Ok(());
    let checked = world.check_kept().and(checked); // [new only]
    checked.err()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: fuzz_play bench|today SEED COMMANDS [wear] [bare]";
    let (Some(ship), Some(seed), Some(commands)) = (args.first(), args.get(1), args.get(2)) else {
        panic!("{usage}");
    };
    let seed: u64 = seed.parse().expect(usage);
    let commands: usize = commands.parse().expect(usage);
    let flag = |name: &str| args[3..].iter().any(|a| a == name);
    let mut rng = Rng::new(seed);
    let mut world = world(ship, seed, flag("bare"));
    if flag("wear") {
        world = worn(&world, &mut rng);
    }
    for step in 0..commands {
        let (command, reloaded) = next_command(&mut world, &mut rng);
        if let Some(what) = reloaded {
            println!("{step} {what}");
        }
        let events = format!("{:?}", world.apply(command));
        if let Some(what) = stale(&world) {
            println!("STALE at step {step}: {what}");
        }
        let save = fnv(save_to_string(&world).as_bytes());
        println!(
            "{step} {command:?} t={} ev={:016x} hash={:016x} save={save:016x} {events:.200}",
            world.seconds(),
            fnv(events.as_bytes()),
            world.state_hash(),
        );
    }
}
