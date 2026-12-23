//! The character screen (`@`, decision D83), like CDDA's: how your body
//! is doing against what's around you. For breath and warmth, what you
//! need beside what you have, and how fast each meter is moving; for
//! energy, how long you've been up and what's next. Every number comes
//! from the world (`World::body_status`), so this only words it.

use nighthawk_api::needs;
use nighthawk_sim::{BREATH_FULL, WARMTH_FULL, World};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::ui;

/// The screen, in the map's place.
pub fn panel(world: &World) -> Paragraph<'static> {
    Paragraph::new(lines(world))
        .wrap(Wrap { trim: false })
        .block(Block::bordered().title(" You "))
}

/// Everything the screen says, a section per need.
pub fn lines(world: &World) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let meters = [
        ui::meter_line("Breath", world.breath(), BREATH_FULL),
        ui::meter_line("Warmth", world.warmth(), WARMTH_FULL),
        ui::energy_line(world),
        ui::nerve_line(world),
    ];
    // No headings: each meter's label says what follows it, and without
    // them everything fits the 80×24 screen.
    let mut lines = Vec::new();
    for (mut meter, need) in meters.into_iter().zip(needs::needs(world)) {
        meter.spans.insert(0, Span::raw("  "));
        meter.push_span(Span::raw(format!("  {}", need.trend)));
        lines.push(meter);
        lines.extend(need.facts.iter().map(|fact| fact_line(fact)));
    }
    lines.push(fact_line(&needs::slower(&world.body_status())));
    lines.extend([Line::raw(""), Line::styled("Esc @ q close", dim)]);
    lines
}

/// One of a need's facts. The words are shared by every front-end, so the
/// terminal's key for sleeping is added here.
fn fact_line(fact: &str) -> Line<'static> {
    match fact {
        needs::CAN_SLEEP => Line::raw("  You can sleep (Z), faster beside a bunk."),
        _ => Line::raw(format!("  {fact}")),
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
    fn once_tired_the_terminal_says_which_key_sleeps() {
        let line = fact_line(needs::CAN_SLEEP).to_string();
        assert_eq!(line, "  You can sleep (Z), faster beside a bunk.");
        // The whole screen, as the game draws it.
        let _ = panel(&room(false, 101, 20));
    }
}
