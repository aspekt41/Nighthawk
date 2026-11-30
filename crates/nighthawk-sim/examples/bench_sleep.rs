//! The sim's speed benchmark (M4.3, decision D90): how long 8 hours of
//! game time takes to work out.
//!
//! ```sh
//! cargo run --release -p nighthawk-sim --example bench_sleep
//! cargo run --release -p nighthawk-sim --example bench_sleep -- bench 1
//! ```
//!
//! With no arguments it runs both ships: the benchmark ship
//! (`tests/bench_ship`), sleeping a full night in its bunk room, and
//! today's ship (`data/maps/aft_ring.json`), waiting out the same 8 hours
//! 5 seconds at a time. The first argument picks one (`bench` or
//! `today`), and a second runs only that many hours (at least 1: you
//! must be 2 hours tired to fall asleep, and a bed halves that), which is
//! quicker under a profiler (see TOOLING.md).
//!
//! It prints how long each took and the state hash at the end, so a
//! speed-up that changes the game shows at once. Only this program reads
//! the clock: the sim never does (D18).

#[path = "../tests/bench_ship/mod.rs"]
mod bench_ship;
#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use nighthawk_sim::{Command, Event, World, load_from_str, save_to_string};

/// A night: 8 hours, in seconds.
const NIGHT_S: u64 = 8 * 3600;

/// Seconds one wait takes.
const WAIT_S: u64 = 5;

/// Sleep pressure lost each second in bed (`body::BED_RECOVERY`).
const BED_RECOVERY: u64 = 4;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ship = args.first().map_or("both", String::as_str);
    let seconds = match args.get(1) {
        Some(hours) => hours.parse::<u64>().expect("hours is a number").max(1) * 3600,
        None => NIGHT_S,
    };
    if matches!(ship, "both" | "bench") {
        run("benchmark ship, sleeping", || sleep_on_bench_ship(seconds));
    }
    if matches!(ship, "both" | "today") {
        run("today's ship, waiting", || wait_on_todays_ship(seconds));
    }
}

/// Times `play`, which returns the world it played and the seconds that
/// passed, and prints the result.
fn run(name: &str, play: impl FnOnce() -> (World, u64)) {
    let start = Instant::now();
    let (world, seconds) = play();
    let taken = start.elapsed();
    println!(
        "{name}: {seconds} s of game time in {:.2} s (state hash {:#018x})",
        taken.as_secs_f64(),
        world.state_hash()
    );
}

/// Builds the benchmark ship with the player tired enough to sleep for
/// `seconds` in the bunk, and sleeps. A save is the only way into a
/// world's state from outside the sim, so the sleep pressure is set there.
fn sleep_on_bench_ship(seconds: u64) -> (World, u64) {
    let world = World::new(common::parse(&bench_ship::json()), 1);
    let text = save_to_string(&world).replace(
        "\"sleep_pressure\": 0",
        &format!("\"sleep_pressure\": {}", seconds * BED_RECOVERY),
    );
    let mut world = load_from_str(&text).expect("the edited save loads");
    let before = world.seconds();
    let events = world.apply(Command::Sleep);
    let slept = world.seconds() - before;
    assert!(
        matches!(events.first(), Some(Event::Slept { woken: false, .. })) && slept == seconds,
        "the sleep should last {seconds} s, but it was {slept} s: {events:?}"
    );
    (world, slept)
}

/// Today's ship from a fresh start, waiting out `seconds`.
fn wait_on_todays_ship(seconds: u64) -> (World, u64) {
    let mut world = common::start_world(1);
    for _ in 0..seconds / WAIT_S {
        world.apply(Command::Wait);
    }
    let waited = world.seconds();
    (world, waited)
}
