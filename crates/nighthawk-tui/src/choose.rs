//! Choosing what a craft is made from (decision D84). When you make
//! something on the crafting screen and a row of what it uses could be
//! filled by two or more different things at hand (steel scrap or glass
//! scrap for a shiv), the screen asks which, one such row at a time, and
//! then makes it from what you chose. With only one way to fill every
//! row, it doesn't ask.

use nighthawk_sim::{Command, ItemRef, PICK_ROWS, Picks, World};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};

use crate::{text, ui};

/// Where the question is: which craft, which of its rows is being asked
/// about, what's been chosen so far, and which answer is highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choosing {
    pub craft: u16,
    pub row: usize,
    pub picks: Picks,
    pub selected: usize,
}

/// What happens after an answer: ask about the next row, or make it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Ask(Choosing),
    Make(Command),
}

/// The first row from `from` on that has a choice to make, if any: two
/// or more things at hand could fill it.
fn next_row(world: &World, craft: u16, from: usize) -> Option<usize> {
    let choices = world.craft_choices(craft);
    (from..choices.len().min(PICK_ROWS)).find(|&row| choices[row].len() >= 2)
}

/// What choosing craft number `craft` does: ask about its first row with
/// a choice, or, with none, make it as it is.
pub fn start(world: &World, craft: u16) -> Next {
    match next_row(world, craft, 0) {
        Some(row) => Next::Ask(Choosing {
            craft,
            row,
            picks: [None; PICK_ROWS],
            selected: 0,
        }),
        None => Next::Make(Command::Craft(craft)),
    }
}

/// The answers to the question, as the items they'd use and how many of
/// each are at hand.
pub fn options(world: &World, choosing: Choosing) -> Vec<(ItemRef, u32)> {
    let mut choices = world.craft_choices(choosing.craft);
    if choosing.row < choices.len() {
        choices.swap_remove(choosing.row)
    } else {
        Vec::new()
    }
}

/// Answers with the highlighted option: then the next question, or the
/// command that makes it from everything chosen.
pub fn answer(world: &World, choosing: Choosing) -> Next {
    let mut picks = choosing.picks;
    let chosen = options(world, choosing)
        .get(choosing.selected)
        .map(|&(item, _)| item);
    picks[choosing.row] = chosen;
    let craft = choosing.craft;
    match next_row(world, craft, choosing.row + 1) {
        Some(row) => Next::Ask(Choosing {
            craft,
            row,
            picks,
            selected: 0,
        }),
        None => Next::Make(Command::CraftWith { craft, picks }),
    }
}

/// The question in the crafting screen's place: what it's for, and each
/// answer with how many are at hand.
pub fn panel(world: &World, choosing: Choosing) -> Paragraph<'static> {
    Paragraph::new(lines(world, choosing)).block(Block::bordered().title(" Crafting "))
}

fn lines(world: &World, choosing: Choosing) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let craft = &world.content().crafts()[usize::from(choosing.craft)];
    let name = ui::item_name(world, &craft.makes);
    let used = &craft.uses[choosing.row];
    let mut lines = vec![
        Line::raw(format!(
            "Make {name} from which {}?",
            ui::use_text(world, used)
        )),
        Line::raw(""),
    ];
    for (n, (item, count)) in options(world, choosing).into_iter().enumerate() {
        let style = if n == choosing.selected {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        let line = format!("  {}  {count} at hand", text::item_name(world, item));
        lines.push(Line::styled(line, style));
    }
    lines.extend([
        Line::raw(""),
        Line::styled("j/k choose   Enter use it   Esc back", dim),
    ]);
    lines
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nighthawk_sim::parse_map;

    /// A lit room on the real content: you in a jumpsuit, carrying two
    /// steel scraps, two copper, one glass, and a length of polyester
    /// cordage and one of cotton.
    pub(crate) fn mixed_world() -> World {
        let rows = ["###E###", "#..@..#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                    "@": {{ "structure": "deck_plating", "items": [
                        {{ "item": "scrap", "material": "steel", "count": 2 }},
                        {{ "item": "scrap", "material": "copper", "count": 2 }},
                        {{ "item": "scrap", "material": "glass" }},
                        {{ "item": "cordage" }},
                        {{ "item": "cordage", "material": "cotton_fabric" }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let mut world = World::new(parse_map(&json, &content).unwrap(), 1);
        let at = world.player();
        let action = world.content().action_index("pick_up").unwrap();
        world.apply(Command::Interact { at, action });
        assert_eq!(world.floor_items().len(), 0, "all picked up");
        world
    }

    pub(crate) fn craft(world: &World, id: &str) -> u16 {
        let mut crafts = world.content().crafts().iter();
        let n = crafts.position(|c| c.id == id).unwrap();
        u16::try_from(n).unwrap()
    }

    fn material(world: &World, id: &str) -> u16 {
        world.content().material_index(id).unwrap()
    }

    #[test]
    fn a_shiv_asks_which_rigid_scrap_and_makes_it_from_the_answer() {
        let world = mixed_world();
        let shiv = craft(&world, "shiv");
        let Next::Ask(asking) = start(&world, shiv) else {
            panic!("steel, copper and glass would all do");
        };
        assert_eq!((asking.row, asking.selected), (0, 0));
        let answers = options(&world, asking);
        let materials: Vec<u16> = answers.iter().map(|(item, _)| item.material).collect();
        let ids = ["steel", "copper", "glass"].map(|id| material(&world, id));
        assert_eq!(materials, ids);
        let glass = Choosing {
            selected: 2,
            ..asking
        };
        let Next::Make(Command::CraftWith { craft, picks }) = answer(&world, glass) else {
            panic!("one row to ask about");
        };
        assert_eq!((craft, picks[0]), (shiv, Some(answers[2].0)));
        let said: Vec<String> = lines(&world, glass)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(said[0], "Make shiv from which 1 rigid scrap?");
        assert_eq!(said[4], "  scrap (Glass)  1 at hand");
        assert!(
            lines(&world, glass)[4]
                .style
                .add_modifier
                .contains(Modifier::REVERSED)
        );
        let _ = panel(&world, glass);
    }

    #[test]
    fn a_hammer_asks_about_each_row_that_has_a_choice_in_turn() {
        let world = mixed_world();
        let hammer = craft(&world, "makeshift_hammer");
        let Next::Ask(scrap) = start(&world, hammer) else {
            panic!("steel or copper");
        };
        let Next::Ask(cordage) = answer(&world, scrap) else {
            panic!("then polyester or cotton cordage");
        };
        assert_eq!(cordage.row, 1);
        assert_eq!(
            cordage.picks[0].map(|i| i.material),
            Some(material(&world, "steel"))
        );
        let Next::Make(Command::CraftWith { picks, .. }) = answer(&world, cordage) else {
            panic!("nothing more to ask");
        };
        assert!(picks[0].is_some() && picks[1].is_some());
    }

    #[test]
    fn with_only_one_way_to_fill_every_row_it_does_not_ask() {
        let world = mixed_world();
        let rags = craft(&world, "rags");
        // Nothing made of fabric is carried, so there's no choice.
        assert_eq!(start(&world, rags), Next::Make(Command::Craft(rags)));
        let nowhere = Choosing {
            craft: rags,
            row: 9,
            picks: [None; PICK_ROWS],
            selected: 0,
        };
        assert!(options(&world, nowhere).is_empty());
    }
}
