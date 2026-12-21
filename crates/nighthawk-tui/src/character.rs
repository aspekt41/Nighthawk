//! The character screen (`@`, decision D83), like CDDA's: how your body
//! is doing against what's around you. For breath and warmth, what you
//! need beside what you have, and how fast each meter is moving; for
//! energy, how long you've been up and what's next. Every number comes
//! from the world (`World::body_status`), so this only words it.

use nighthawk_sim::{
    BREATH_FULL, BodyStatus, COMFORT_MK, SAFE_O2_PA, Tiredness, Unease, WARMTH_FULL, World,
};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::{describe, text, ui};

/// The screen, in the map's place.
pub fn panel(world: &World) -> Paragraph<'static> {
    Paragraph::new(lines(world))
        .wrap(Wrap { trim: false })
        .block(Block::bordered().title(" You "))
}

/// Everything the screen says, a section per need.
pub fn lines(world: &World) -> Vec<Line<'static>> {
    let status = world.body_status();
    let dim = Style::new().fg(Color::DarkGray);
    // No headings: each meter's label says what follows it, and without
    // them everything fits the 80×24 screen.
    let mut lines = breathing(world, &status);
    lines.extend(warmth(world, &status));
    lines.extend(energy(world, &status));
    lines.extend(nerve(world, &status));
    lines.push(Line::raw(slower(&status)));
    lines.extend([Line::raw(""), Line::styled("Esc @ q close", dim)]);
    lines
}

/// A meter's line with which way it's going after it.
fn meter(label: &str, value: u32, full: u32, per_s: i64) -> Line<'static> {
    let mut line = ui::meter_line(label, value, full);
    line.push_span(Span::raw(format!("  {}", trend(value, full, per_s))));
    line
}

/// Which way a meter is going, in words: "steady" while full, "full in
/// 0:20" while it fills, "out in 1:05" while it falls.
fn trend(value: u32, full: u32, per_s: i64) -> String {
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
fn kpa(pa: u32) -> String {
    let tenths = (pa + 50) / 100;
    format!("{}.{} kPa", tenths / 10, tenths % 10)
}

fn breathing(world: &World, status: &BodyStatus) -> Vec<Line<'static>> {
    let mut lines = vec![
        meter("  Breath", world.breath(), BREATH_FULL, status.breath_per_s),
        Line::raw(format!(
            "  O₂ you breathe {}; you need {}.",
            kpa(status.o2_pa),
            kpa(SAFE_O2_PA)
        )),
    ];
    if status.suit_sealed {
        let left = world.suit_seconds_left().unwrap_or(0);
        lines.push(Line::raw(format!(
            "  Your sealed suit feeds you: {} of air left.",
            duration(u64::from(left))
        )));
    } else {
        lines.push(Line::raw(format!(
            "  CO₂ here {} Pa; you add about 2 Pa every 3 s.",
            status.co2_pa
        )));
    }
    lines
}

fn warmth(world: &World, status: &BodyStatus) -> Vec<Line<'static>> {
    vec![
        meter("  Warmth", world.warmth(), WARMTH_FULL, status.warmth_per_s),
        Line::raw(format!(
            "  It feels {} here; you need {}.",
            describe::celsius(status.feels_mk),
            describe::celsius(COMFORT_MK)
        )),
        Line::raw(format!(
            "  Your body gives off {} W into the air around you.",
            status.body_heat_w
        )),
    ]
}

fn energy(world: &World, status: &BodyStatus) -> Vec<Line<'static>> {
    let mut energy = ui::energy_line(world);
    energy.spans.insert(0, Span::raw("  "));
    energy.push_span(Span::raw(format!("  {}", tiredness_name(status.tiredness))));
    let up = format!("  Up {}", hours(status.awake_s));
    let next = match status.next {
        Some((level, seconds)) => {
            format!("{up}; {} in {}.", tiredness_name(level), duration(seconds))
        }
        None => format!("{up}. You can't get more tired."),
    };
    let sleep = if !status.can_sleep {
        "  Not tired enough to sleep yet: up 2 h first."
    } else if status.unease_level >= Unease::Frightened {
        "  Too frightened to sleep here: find the light."
    } else {
        "  You can sleep (Z), faster beside a bunk."
    };
    vec![energy, Line::raw(next), Line::raw(sleep)]
}

/// Your nerve (D88): its meter, which way it's going, and why.
fn nerve(world: &World, status: &BodyStatus) -> Vec<Line<'static>> {
    let mut nerve = ui::nerve_line(world);
    nerve.spans.insert(0, Span::raw("  "));
    let trend = match status.unease_per_s {
        1.. => "fraying",
        _ if status.unease > 0 => "steadying",
        _ => "steady",
    };
    nerve.push_span(Span::raw(format!("  {trend}")));
    let why = match status.dark_in_view {
        _ if status.feels_safe && status.dark_in_view > 0 => {
            "  Beside your stasis chamber you feel safe.".to_string()
        }
        0 => "  Nothing dark in view: you're calming down.".to_string(),
        n => format!("  {n} dark tiles in view: find light, shut the door."),
    };
    vec![nerve, Line::raw(why)]
}

/// How much slower everything is, and why: tiredness and unease add up.
fn slower(status: &BodyStatus) -> String {
    let (tired, uneasy) = (status.tired_slowdown, status.unease_slowdown);
    match status.slowdown_percent {
        0 => "  Nothing slows you yet.".to_string(),
        p => format!("  Everything takes {p}% longer: tired {tired}%, uneasy {uneasy}%."),
    }
}

/// How tired you are, in a word or two.
fn tiredness_name(level: Tiredness) -> &'static str {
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
    use nighthawk_sim::{Command, parse_map};

    /// A lit room on the real content, you in a jumpsuit (and the rescue
    /// suit, its canister full, if `suit`), its air at `pressure` kPa and
    /// `celsius`.
    fn room(suit: bool, pressure: u32, celsius: i32) -> World {
        let rows = ["HHHEHHH", "H.....H", "H..@..H", "HHHHHHH"];
        let wears = if suit {
            r#"{ "item": "jumpsuit" }, { "item": "rescue_suit", "charge_percent": 100 }"#
        } else {
            r#"{ "item": "jumpsuit" }"#
        };
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {wears} ],
                 "legend": {{ "H": "hull_plating", ".": "deck_plating", "@": "deck_plating",
                             "E": "emergency_light" }},
                 "decks": [ {{ "rows": {rows:?}, "pressure": {pressure},
                              "temperature": {celsius} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    fn texts(world: &World) -> Vec<String> {
        lines(world).iter().map(ToString::to_string).collect()
    }

    #[test]
    fn in_good_air_each_need_is_steady_and_says_what_you_need() {
        let said = texts(&room(false, 101, 20));
        let expected = [
            "  Breath 100% █████  steady",
            "  O₂ you breathe 21.5 kPa; you need 14.0 kPa.",
            "  Warmth 100% █████  steady",
            "  It feels 20.0 °C here; you need 10.0 °C.",
            "  Your body gives off 100 W into the air around you.",
            "  Energy 100% █████  rested",
            "  Up 0 h 0 min; tired in 16 h 0 min.",
            "  Nothing slows you yet.",
            "  Not tired enough to sleep yet: up 2 h first.",
            "Esc @ q close",
        ];
        for line in expected {
            assert!(said.contains(&line.to_string()), "{line:?} in {said:#?}");
        }
        assert!(said.iter().any(|l| l.starts_with("  CO₂ here ")));
    }

    #[test]
    fn in_the_cold_warmth_falls_and_says_when_you_would_black_out() {
        let mut world = room(false, 101, -30);
        world.apply(Command::Wait);
        let said = texts(&world);
        let warmth = said.iter().find(|l| l.starts_with("  Warmth")).unwrap();
        // At -30 °C, and colder by the hull, in about three quarters of
        // an hour.
        assert!(warmth.contains("falling: out cold in 4"), "{warmth}");
    }

    #[test]
    fn in_vacuum_a_sealed_suit_says_how_much_air_it_has_left() {
        let mut world = room(true, 0, 20);
        world.apply(Command::Wait);
        let said = texts(&world);
        let suit = said.iter().find(|l| l.contains("sealed suit")).unwrap();
        assert!(suit.ends_with("of air left."), "{suit}");
        assert!(said.contains(&"  O₂ you breathe 14.0 kPa; you need 14.0 kPa.".to_string()));
    }

    #[test]
    fn in_vacuum_without_a_suit_breath_falls_in_seconds() {
        let mut world = room(false, 0, 20);
        world.apply(Command::Wait);
        let said = texts(&world);
        let breath = said.iter().find(|l| l.starts_with("  Breath")).unwrap();
        assert!(breath.contains("falling: out cold in 0:"), "{breath}");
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
        let world = room(false, 101, 20);
        let spent = BodyStatus {
            awake_s: 50 * 3600,
            tiredness: Tiredness::Spent,
            slowdown_percent: 100,
            next: None,
            can_sleep: true,
            ..world.body_status()
        };
        let said: Vec<String> = energy(&world, &spent)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(said[1], "  Up 50 h 0 min. You can't get more tired.");
        assert_eq!(said[2], "  You can sleep (Z), faster beside a bunk.");
        let both = BodyStatus {
            slowdown_percent: 125,
            tired_slowdown: 100,
            unease_slowdown: 25,
            ..spent
        };
        assert_eq!(
            slower(&both),
            "  Everything takes 125% longer: tired 100%, uneasy 25%."
        );
        let frightened = BodyStatus {
            unease_level: Unease::Frightened,
            ..spent
        };
        let said = energy(&world, &frightened)[2].to_string();
        assert_eq!(said, "  Too frightened to sleep here: find the light.");
        // The whole screen, as the game draws it.
        let _ = panel(&world);
    }

    #[test]
    fn nerve_says_which_way_it_is_going_and_why() {
        let world = room(false, 101, 20);
        let status = world.body_status();
        let said = |status: &BodyStatus| -> Vec<String> {
            nerve(&world, status)
                .iter()
                .map(ToString::to_string)
                .collect()
        };
        let dark = BodyStatus {
            dark_in_view: 12,
            unease_per_s: 12,
            feels_safe: false,
            ..status
        };
        assert!(said(&dark)[0].ends_with("fraying"), "{:?}", said(&dark));
        assert_eq!(
            said(&dark)[1],
            "  12 dark tiles in view: find light, shut the door."
        );
        let lit = BodyStatus {
            dark_in_view: 0,
            unease: 500,
            unease_per_s: -60,
            feels_safe: true,
            ..status
        };
        assert!(said(&lit)[0].ends_with("steadying"));
        assert_eq!(
            said(&lit)[1],
            "  Nothing dark in view: you're calming down."
        );
        let calm = BodyStatus { unease: 0, ..lit };
        assert!(said(&calm)[0].ends_with("steady"));
        let by_the_chamber = BodyStatus {
            dark_in_view: 5,
            ..lit
        };
        assert_eq!(
            said(&by_the_chamber)[1],
            "  Beside your stasis chamber you feel safe."
        );
    }
}
