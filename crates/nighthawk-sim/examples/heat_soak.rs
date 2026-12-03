//! How warm the stasis bay stays over days (D96): a tuning aid for the
//! heat in walls and floors, too slow for a test.
//!
//! ```sh
//! cargo run --release -p nighthawk-sim --example heat_soak           # 3 days
//! cargo run --release -p nighthawk-sim --example heat_soak -- 14 24  # 2 weeks, daily
//! cargo run --release -p nighthawk-sim --example heat_soak -- 3 6 aft_ring
//! ```
//!
//! On the Nighthawk it starts the bay as the new players' guide leaves it
//! (docs/new-players.md): the emergency generator running, the bay sealed
//! and lit, an oxygen scrubber on the cable two steps east of your stasis
//! chamber. Then you wait there, awake, for the given number of days
//! (default 3), and every few hours (default 6) it prints the air where
//! you stand, the floor under you, the bay's far corner, the deck's walls
//! and floors on average, and the ship's heat lost and added so far. With
//! `aft_ring` it waits on the small test ring instead, from its start.

#[path = "../tests/common/mod.rs"]
mod common;

use nighthawk_sim::{Command, HEAT_PER_JOULE, Pos, World, mk_to_tenths_celsius};

/// A tile in the far north-west corner of the Nighthawk's stasis bay.
const FAR_CORNER: Pos = Pos::new(14, 3, 0);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: usize, default: u64| args.get(n).map_or(default, |a| a.parse().unwrap());
    let (days, every) = (number(0, 3), number(1, 6).max(1));
    let mut world = match args.get(2).map(String::as_str) {
        Some("aft_ring") => common::start_world(1),
        _ => sealed_bay(),
    };
    println!("hour  air here  floor here  far corner  deck walls+floors  lost MJ  added MJ");
    for hour in 1..=days * 24 {
        while world.seconds() < hour * 3600 {
            world.apply(Command::Wait);
        }
        if hour % every == 0 {
            report(&world, hour);
        }
    }
}

/// The Nighthawk as the new players' guide leaves its stasis bay.
fn sealed_bay() -> World {
    let path = common::data_dir().join("maps/nighthawk.json");
    let text = std::fs::read_to_string(path).expect("the Nighthawk is readable");
    let first_furniture = r#"{ "at": [2, 2], "furniture": "water_tank" },"#;
    let scrubber = r#"{ "at": [30, 12], "furniture": "oxygen_scrubber" },"#;
    let text = text
        .replacen(
            r#"["emergency_generator_blown", 1]"#,
            r#"["emergency_generator", 1]"#,
            1,
        )
        .replacen(first_furniture, &format!("{first_furniture} {scrubber}"), 1);
    World::new(common::parse(&text), 1)
}

/// One line of the table, for `hour`.
fn report(world: &World, hour: u64) {
    let map = world.map();
    let here = world.player();
    let mega = |heat: u64| heat / HEAT_PER_JOULE / 1_000_000;
    println!(
        "{hour:4}  {:>8}  {:>10}  {:>10}  {:>17}  {:>7}  {:>8}",
        celsius(map.temperature(here)),
        celsius(map.solid_temperature(here)),
        celsius(map.temperature(FAR_CORNER)),
        celsius(deck_solid_mean(world, here.z)),
        mega(map.heat_lost()),
        mega(map.heat_added()),
    );
}

/// The average temperature of deck `z`'s walls and floors, in mK.
fn deck_solid_mean(world: &World, z: i32) -> Option<u32> {
    let map = world.map();
    let on_deck = map.positions().filter(|p| p.z == z);
    let all: Vec<u64> = on_deck
        .filter_map(|p| map.solid_temperature(p))
        .map(u64::from)
        .collect();
    let mean = all.iter().sum::<u64>().checked_div(all.len() as u64)?;
    u32::try_from(mean).ok()
}

/// A temperature in mK as °C to a tenth, or `--`.
fn celsius(mk: Option<u32>) -> String {
    mk.map_or("--".into(), |mk| {
        let tenths = mk_to_tenths_celsius(mk);
        format!("{:.1}", f64::from(tenths) / 10.0)
    })
}
