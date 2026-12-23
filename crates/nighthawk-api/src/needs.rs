//! How your body is doing against what's around you (decision D83). For
//! breath and warmth, what you need beside what you have, and how fast
//! each meter is moving; for energy, how long you've been up and what's
//! next. Every number comes from the world (`World::body_status`), so this
//! only words it.

use nighthawk_sim::{
    BREATH_FULL, BodyStatus, COMFORT_MK, SAFE_O2_PA, Tiredness, Unease, WARMTH_FULL, World,
};

use crate::{describe, text};

/// One of your needs: its meter's id (as in `Meter`), which way it's
/// going, and what's behind that, a sentence each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub id: &'static str,
    pub trend: String,
    pub facts: Vec<String>,
}

/// Your four needs: breath, warmth, energy and nerve.
pub fn needs(world: &World) -> [Need; 4] {
    let status = world.body_status();
    [
        breathing(world, &status),
        warmth(world, &status),
        energy(&status),
        nerve(&status),
    ]
}

/// Which way a meter is going, in words: "steady" while full, "full in
/// 0:20" while it fills, "out in 1:05" while it falls.
pub fn trend(value: u32, full: u32, per_s: i64) -> String {
    let after = |left: u32| {
        let per_s = per_s.unsigned_abs().max(1);
        duration(u64::from(left).div_ceil(per_s))
    };
    match per_s {
        0.. if value >= full => "steady".into(),
        0.. => format!("full in {}", after(full - value)),
        _ => format!("falling: out cold in {}", after(value)),
    }
}

/// A length of time: "0:45" under an hour, else "3 h 20 min".
fn duration(seconds: u64) -> String {
    if seconds < 3600 {
        return text::minutes_seconds(u32::try_from(seconds).unwrap_or(u32::MAX));
    }
    hours(seconds)
}

/// A long time, in hours and minutes: "0 h 5 min", "16 h 0 min".
fn hours(seconds: u64) -> String {
    let minutes = seconds / 60;
    format!("{} h {} min", minutes / 60, minutes % 60)
}

/// Pascals as kilopascals with one decimal: 21_270 → "21.3 kPa".
pub fn kpa(pa: u32) -> String {
    let tenths = (pa + 50) / 100;
    format!("{}.{} kPa", tenths / 10, tenths % 10)
}

fn breathing(world: &World, status: &BodyStatus) -> Need {
    let have = kpa(status.o2_pa);
    let air = if status.suit_sealed {
        let left = duration(u64::from(world.suit_seconds_left().unwrap_or(0)));
        format!("Your sealed suit feeds you: {left} of air left.")
    } else {
        let co2 = status.co2_pa;
        format!("CO₂ here {co2} Pa; you add about 2 Pa every 3 s.")
    };
    Need {
        id: "breath",
        trend: trend(world.breath(), BREATH_FULL, status.breath_per_s),
        facts: vec![
            format!("O₂ you breathe {have}; you need {}.", kpa(SAFE_O2_PA)),
            air,
        ],
    }
}

fn warmth(world: &World, status: &BodyStatus) -> Need {
    Need {
        id: "warmth",
        trend: trend(world.warmth(), WARMTH_FULL, status.warmth_per_s),
        facts: vec![
            format!(
                "It feels {} here; you need {}.",
                describe::celsius(status.feels_mk),
                describe::celsius(COMFORT_MK)
            ),
            format!(
                "Your body gives off {} W into the air around you.",
                status.body_heat_w
            ),
        ],
    }
}

/// What you're told once you're tired enough to sleep.
pub const CAN_SLEEP: &str = "You can sleep, faster beside a bunk.";

fn energy(status: &BodyStatus) -> Need {
    let up = format!("Up {}", hours(status.awake_s));
    let next = match status.next {
        Some((level, seconds)) => {
            format!("{up}; {} in {}.", tiredness_name(level), duration(seconds))
        }
        None => format!("{up}. You can't get more tired."),
    };
    let sleep = if !status.can_sleep {
        "Not tired enough to sleep yet: up 2 h first."
    } else if status.unease_level >= Unease::Frightened {
        "Too frightened to sleep here: find the light."
    } else {
        CAN_SLEEP
    };
    Need {
        id: "energy",
        trend: tiredness_name(status.tiredness).into(),
        facts: vec![next, sleep.into()],
    }
}

/// Your nerve (D88): which way it's going, and why.
fn nerve(status: &BodyStatus) -> Need {
    let trend = match status.unease_per_s {
        1.. => "fraying",
        _ if status.unease > 0 => "steadying",
        _ => "steady",
    };
    let why = match status.dark_in_view {
        _ if status.feels_safe && status.dark_in_view > 0 => {
            "Beside your stasis chamber you feel safe.".to_string()
        }
        0 => "Nothing dark in view: you're calming down.".to_string(),
        n => format!("{n} dark tiles in view: find light, shut the door."),
    };
    Need {
        id: "nerve",
        trend: trend.into(),
        facts: vec![why],
    }
}

/// How much slower everything is, and why: tiredness and unease add up.
pub fn slower(status: &BodyStatus) -> String {
    let (tired, uneasy) = (status.tired_slowdown, status.unease_slowdown);
    match status.slowdown_percent {
        0 => "Nothing slows you yet.".to_string(),
        p => format!("Everything takes {p}% longer: tired {tired}%, uneasy {uneasy}%."),
    }
}

/// How tired you are, in a word or two.
pub fn tiredness_name(level: Tiredness) -> &'static str {
    match level {
        Tiredness::Rested => "rested",
        Tiredness::Tired => "tired",
        Tiredness::VeryTired => "very tired",
        Tiredness::Exhausted => "exhausted",
        Tiredness::Spent => "spent",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{data_dir, load_content};
    use nighthawk_sim::parse_map;

    /// A lit, airy room of the shipped content, you in the middle.
    fn room() -> World {
        let rows = ["HHHEHHH", "H.....H", "H..@..H", "HHHHHHH"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "H": "hull_plating", ".": "deck_plating", "@": "deck_plating",
                             "E": "emergency_light" }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let content = load_content(&data_dir().unwrap()).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    #[test]
    fn a_meter_coming_back_says_when_it_will_be_full() {
        assert_eq!(trend(500, 1000, 50), "full in 0:10");
        assert_eq!(trend(1000, 1000, 50), "steady");
        assert_eq!(trend(100, 1000, -10), "falling: out cold in 0:10");
        assert_eq!(duration(3 * 3600 + 20 * 60), "3 h 20 min");
        assert_eq!(kpa(21_270), "21.3 kPa");
    }

    #[test]
    fn each_level_of_tiredness_has_a_name() {
        let names = [
            Tiredness::Rested,
            Tiredness::Tired,
            Tiredness::VeryTired,
            Tiredness::Exhausted,
            Tiredness::Spent,
        ]
        .map(tiredness_name);
        assert_eq!(
            names,
            ["rested", "tired", "very tired", "exhausted", "spent"]
        );
    }

    #[test]
    fn when_tired_it_says_how_much_slower_you_are_and_that_you_can_sleep() {
        let world = room();
        let spent = BodyStatus {
            awake_s: 50 * 3600,
            tiredness: Tiredness::Spent,
            slowdown_percent: 100,
            next: None,
            can_sleep: true,
            ..world.body_status()
        };
        let said = energy(&spent);
        assert_eq!(said.trend, "spent");
        assert_eq!(said.facts[0], "Up 50 h 0 min. You can't get more tired.");
        assert_eq!(said.facts[1], "You can sleep, faster beside a bunk.");
        let both = BodyStatus {
            slowdown_percent: 125,
            tired_slowdown: 100,
            unease_slowdown: 25,
            ..spent
        };
        assert_eq!(
            slower(&both),
            "Everything takes 125% longer: tired 100%, uneasy 25%."
        );
        let frightened = BodyStatus {
            unease_level: Unease::Frightened,
            ..spent
        };
        let said = energy(&frightened).facts.remove(1);
        assert_eq!(said, "Too frightened to sleep here: find the light.");
    }

    #[test]
    fn nerve_says_which_way_it_is_going_and_why() {
        let world = room();
        let status = world.body_status();
        let dark = BodyStatus {
            dark_in_view: 12,
            unease_per_s: 12,
            feels_safe: false,
            ..status
        };
        assert!(nerve(&dark).trend == "fraying");
        assert_eq!(
            nerve(&dark).facts[0],
            "12 dark tiles in view: find light, shut the door."
        );
        let lit = BodyStatus {
            dark_in_view: 0,
            unease: 500,
            unease_per_s: -60,
            feels_safe: true,
            ..status
        };
        assert!(nerve(&lit).trend == "steadying");
        assert_eq!(
            nerve(&lit).facts[0],
            "Nothing dark in view: you're calming down."
        );
        let calm = BodyStatus { unease: 0, ..lit };
        assert!(nerve(&calm).trend == "steady");
        let by_the_chamber = BodyStatus {
            dark_in_view: 5,
            ..lit
        };
        assert_eq!(
            nerve(&by_the_chamber).facts[0],
            "Beside your stasis chamber you feel safe."
        );
    }
}
