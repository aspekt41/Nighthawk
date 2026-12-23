//! Making things: crafts and constructions, what they use and make, and
//! choosing what to make them from (decision D84). When a row of what
//! something uses could be filled by two or more different things at hand
//! (steel scrap or glass scrap for a shiv), a front-end asks which, one
//! such row at a time, and then makes or builds it from what was chosen.
//! With only one way to fill every row, there's nothing to ask.

use nighthawk_sim::{Builds, CraftMaterial, ItemRef, ItemType, PICK_ROWS, Picks, Use, World};
use serde::{Deserialize, Serialize};

use crate::describe::{duration, item_name, levels_text, made_name, use_text};
use crate::text::{self, a_or_an};

/// What the question is about: craft number `.0`, or construction
/// number `.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Making {
    Craft(u16),
    Build(u16),
}

/// A question: what it's about, which of its rows is being asked about,
/// and what's been chosen so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub making: Making,
    pub row: usize,
    pub picks: Picks,
}

/// What happens after an answer: ask about the next row, or go ahead
/// with everything chosen (rows with no choice are `None`, the world's
/// pick).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Ask(Question),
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
        Some(row) => Next::Ask(Question { making, row, picks }),
        None => Next::Done(making, picks),
    }
}

/// What choosing `making` does: ask about its first row with a choice,
/// or, with none, go ahead as it is.
pub fn start(world: &World, making: Making) -> Next {
    ask_from(world, making, 0, [None; PICK_ROWS])
}

/// The answers to `question`, as the items they'd use and how many of
/// each are at hand.
pub fn options(world: &World, question: Question) -> Vec<(ItemRef, u32)> {
    let mut choices = choices(world, question.making);
    if question.row < choices.len().min(PICK_ROWS) {
        choices.swap_remove(question.row)
    } else {
        Vec::new()
    }
}

/// Answers `question` with `item`: then the next question, or go ahead
/// with everything chosen.
pub fn answer(world: &World, question: Question, item: Option<ItemRef>) -> Next {
    let mut picks = question.picks;
    // `get_mut`, not `[]`: a question can come from outside the program,
    // so its row could be any number.
    if let Some(pick) = picks.get_mut(question.row) {
        *pick = item;
    }
    let next = question.row.saturating_add(1);
    ask_from(world, question.making, next, picks)
}

/// The question in words, "Make shiv from which 1 rigid scrap?", or
/// `None` if there's no such craft, construction or row.
pub fn asks(world: &World, question: Question) -> Option<String> {
    let content = world.content();
    let (doing, uses) = match question.making {
        Making::Craft(n) => {
            let craft = content.crafts().get(usize::from(n))?;
            let name = item_name(world, &craft.makes);
            (format!("Make {name}"), &craft.uses)
        }
        Making::Build(n) => {
            let c = content.constructions().get(usize::from(n))?;
            let name = text::construction_name(world, n);
            (format!("Build the {name}"), &c.uses)
        }
    };
    let used = use_text(world, uses.get(question.row)?);
    Some(format!("{doing} from which {used}?"))
}

/// Everything in `uses`, with how many: "3 metal metal plate, 4 fasteners".
pub fn uses_text(world: &World, uses: &[Use]) -> String {
    let uses: Vec<String> = uses.iter().map(|u| use_text(world, u)).collect();
    uses.join(", ")
}

/// Facts about something you could make, a sentence each, and its
/// description.
pub struct Facts {
    pub facts: Vec<String>,
    pub about: String,
}

/// The type of what craft number `number` makes.
pub fn made_kind(world: &World, number: u16) -> Option<&ItemType> {
    let craft = world.content().crafts().get(usize::from(number))?;
    let kind = world.item_type_index(&craft.makes)?;
    world.item_types().get(usize::from(kind))
}

/// What craft number `number` makes: how many and of what, the tools it
/// needs, how a workbench helps, and the qualities the made item has.
pub fn craft_facts(world: &World, number: u16) -> Facts {
    let craft = &world.content().crafts()[usize::from(number)];
    let made = made_name(world, &craft.makes, craft.count);
    let mut facts = vec![format!("Makes {made}{}.", of_what(craft.material))];
    if !craft.needs.is_empty() {
        facts.push(needs_text(&craft.needs));
    }
    let here = world.craft_seconds(craft);
    if let Some(bench) = world.workbench()
        && here < craft.seconds
    {
        facts.push(format!(
            "At the {} it takes {}, not {}.",
            bench.name,
            duration(here),
            duration(craft.seconds)
        ));
    }
    let kind = made_kind(world, number);
    if let Some(kind) = kind
        && !kind.qualities.is_empty()
    {
        facts.push(format!("It has {}.", levels_text(&kind.qualities)));
    }
    Facts {
        facts,
        about: kind.map_or_else(String::new, |k| k.description.clone()),
    }
}

/// What construction number `number` builds: what and of what, what it
/// goes on, and the tools it needs.
pub fn build_facts(world: &World, number: u16) -> Facts {
    let content = world.content();
    let construction = &content.constructions()[usize::from(number)];
    let name = text::construction_name(world, number);
    let on: Vec<&str> = construction
        .on
        .iter()
        .filter_map(|id| content.structures().iter().find(|s| &s.id == id))
        .map(|s| s.name.as_str())
        .collect();
    // Cable runs through what's there; anything else is built on it.
    let goes = match construction.builds() {
        Builds::Cable(_) => "Runs through",
        _ => "Goes on",
    };
    let of = of_what(construction.material);
    let mut facts = vec![
        format!("Builds {}{of}.", a_or_an(&name)),
        format!("{goes} {}, beside you.", on.join(" or ")),
    ];
    if !construction.needs.is_empty() {
        facts.push(needs_text(&construction.needs));
    }
    Facts {
        facts,
        about: built_description(world, construction.builds()),
    }
}

fn of_what(material: CraftMaterial) -> &'static str {
    match material {
        CraftMaterial::FromUsed => ", of the material used",
        CraftMaterial::Own => "",
    }
}

fn needs_text(needs: &nighthawk_sim::Levels) -> String {
    format!("Needs a tool with {}.", levels_text(needs))
}

fn built_description(world: &World, builds: Builds) -> String {
    let content = world.content();
    let found = match builds {
        Builds::Structure(id) => {
            let mut all = content.structures().iter();
            all.find(|s| s.id == id).map(|s| &s.description)
        }
        Builds::Furniture(id) => {
            let mut all = content.furniture().iter();
            all.find(|f| f.id == id).map(|f| &f.description)
        }
        Builds::Cable(id) => {
            let mut all = content.cables().iter();
            all.find(|k| k.id == id).map(|k| &k.description)
        }
    };
    found.cloned().unwrap_or_default()
}
