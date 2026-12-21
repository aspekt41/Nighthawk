//! Choosing what something is made from (decision D84). When you make
//! something on the crafting screen, or build something on the build
//! screen, and a row of what it uses could be filled by two or more
//! different things at hand (steel scrap or glass scrap for a shiv), the
//! screen asks which, one such row at a time, and then makes or builds it
//! from what you chose. With only one way to fill every row, it doesn't
//! ask.

use nighthawk_sim::{ItemRef, PICK_ROWS, Picks, Use, World};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};

use crate::{describe, text};

/// What the question is about: craft number `.0`, or construction
/// number `.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Making {
    Craft(u16),
    Build(u16),
}

/// Where the question is: what it's about, which of its rows is being
/// asked about, what's been chosen so far, and which answer is
/// highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choosing {
    pub making: Making,
    pub row: usize,
    pub picks: Picks,
    pub selected: usize,
}

/// What happens after an answer: ask about the next row, or go ahead
/// with everything chosen (rows with no choice are `None`, the world's
/// pick).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Ask(Choosing),
    Done(Making, Picks),
}

/// What could fill each row of what `making` uses, from the world.
fn choices(world: &World, making: Making) -> Vec<Vec<(ItemRef, u32)>> {
    match making {
        Making::Craft(craft) => world.craft_choices(craft),
        Making::Build(construction) => world.build_choices(construction),
    }
}

/// The first row from `from` on that has a choice to make, if any: two
/// or more things at hand could fill it.
fn next_row(world: &World, making: Making, from: usize) -> Option<usize> {
    let choices = choices(world, making);
    (from..choices.len().min(PICK_ROWS)).find(|&row| choices[row].len() >= 2)
}

/// Asks about the first row from `from` with a choice, or, with none
/// left, goes ahead with `picks`.
fn ask_from(world: &World, making: Making, from: usize, picks: Picks) -> Next {
    match next_row(world, making, from) {
        Some(row) => Next::Ask(Choosing {
            making,
            row,
            picks,
            selected: 0,
        }),
        None => Next::Done(making, picks),
    }
}

/// What choosing `making` does: ask about its first row with a choice,
/// or, with none, go ahead as it is.
pub fn start(world: &World, making: Making) -> Next {
    ask_from(world, making, 0, [None; PICK_ROWS])
}

/// The answers to the question, as the items they'd use and how many of
/// each are at hand.
pub fn options(world: &World, choosing: Choosing) -> Vec<(ItemRef, u32)> {
    let mut choices = choices(world, choosing.making);
    if choosing.row < choices.len() {
        choices.swap_remove(choosing.row)
    } else {
        Vec::new()
    }
}

/// Answers with the highlighted option: then the next question, or go
/// ahead with everything chosen.
pub fn answer(world: &World, choosing: Choosing) -> Next {
    let mut picks = choosing.picks;
    let options = options(world, choosing);
    picks[choosing.row] = options.get(choosing.selected).map(|&(item, _)| item);
    ask_from(world, choosing.making, choosing.row + 1, picks)
}

/// The question in the crafting or build screen's place: what it's for,
/// and each answer with how many are at hand.
pub fn panel(world: &World, choosing: Choosing) -> Paragraph<'static> {
    let title = match choosing.making {
        Making::Craft(_) => " Crafting ",
        Making::Build(_) => " Build ",
    };
    Paragraph::new(lines(world, choosing)).block(Block::bordered().title(title))
}

/// What the question is about, as words, and what it uses.
fn about(world: &World, making: Making) -> (String, &[Use]) {
    let content = world.content();
    match making {
        Making::Craft(n) => {
            let craft = &content.crafts()[usize::from(n)];
            let name = describe::item_name(world, &craft.makes);
            (format!("Make {name}"), &craft.uses)
        }
        Making::Build(n) => {
            let c = &content.constructions()[usize::from(n)];
            let name = text::construction_name(world, n);
            (format!("Build the {name}"), &c.uses)
        }
    }
}

fn lines(world: &World, choosing: Choosing) -> Vec<Line<'static>> {
    let dim = Style::new().fg(Color::DarkGray);
    let (doing, uses) = about(world, choosing.making);
    let used = &uses[choosing.row];
    let mut lines = vec![
        Line::raw(format!(
            "{doing} from which {}?",
            describe::use_text(world, used)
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
    use nighthawk_sim::{Command, parse_map};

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
        let Next::Ask(asking) = start(&world, Making::Craft(shiv)) else {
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
        let Next::Done(making, picks) = answer(&world, glass) else {
            panic!("one row to ask about");
        };
        assert_eq!(
            (making, picks[0]),
            (Making::Craft(shiv), Some(answers[2].0))
        );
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
        let Next::Ask(scrap) = start(&world, Making::Craft(hammer)) else {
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
        let Next::Done(_, picks) = answer(&world, cordage) else {
            panic!("nothing more to ask");
        };
        assert!(picks[0].is_some() && picks[1].is_some());
    }

    #[test]
    fn with_only_one_way_to_fill_every_row_it_does_not_ask() {
        let world = mixed_world();
        let rags = craft(&world, "rags");
        // Nothing made of fabric is carried, so there's no choice.
        let rags = Making::Craft(rags);
        assert_eq!(start(&world, rags), Next::Done(rags, [None; PICK_ROWS]));
        let nowhere = Choosing {
            making: rags,
            row: 9,
            picks: [None; PICK_ROWS],
            selected: 0,
        };
        assert!(options(&world, nowhere).is_empty());
    }

    /// A lit room on the real content: you in a jumpsuit, carrying two
    /// steel and two aluminium plates, two pipes and four fasteners, with
    /// a wrench, and the number of the partition wall they build.
    pub(crate) fn plate_world() -> (World, u16) {
        let rows = ["###E###", "#..@..#", "#.....#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "jumpsuit" }} ],
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                    "@": {{ "structure": "deck_plating", "items": [
                        {{ "item": "wrench" }},
                        {{ "item": "metal_plate", "material": "steel", "count": 2 }},
                        {{ "item": "metal_plate", "material": "aluminium_alloy", "count": 2 }},
                        {{ "item": "metal_pipe", "count": 2 }},
                        {{ "item": "fasteners", "count": 4 }} ] }} }},
                 "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let content = crate::content::load_content(&data).unwrap();
        let mut world = World::new(parse_map(&json, &content).unwrap(), 1);
        let at = world.player();
        let action = world.content().action_index("pick_up").unwrap();
        world.apply(Command::Interact { at, action });
        assert!(world.floor_items().is_empty(), "all picked up");
        let mut constructions = world.content().constructions().iter();
        let wall = constructions
            .position(|c| c.id == "partition_wall")
            .unwrap();
        (world, u16::try_from(wall).unwrap())
    }

    #[test]
    fn a_partition_wall_asks_which_metal_plate_to_build_it_of() {
        let (world, wall) = plate_world();
        let wall = Making::Build(wall);
        let Next::Ask(asking) = start(&world, wall) else {
            panic!("steel or aluminium plate");
        };
        assert_eq!(options(&world, asking).len(), 2);
        let said: Vec<String> = lines(&world, asking)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            said[0],
            "Build the partition wall from which 2 metal plate?"
        );
        let Next::Done(making, picks) = answer(&world, asking) else {
            panic!("the pipe and fasteners are all alike");
        };
        assert_eq!(making, wall);
        assert!(picks[0].is_some() && picks[1].is_none());
        let _ = panel(&world, asking);
    }
}
