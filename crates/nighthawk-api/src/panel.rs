//! Everything the terminal shows on a screen of its own (your pockets, the
//! crafting list, how your body is doing), as plain data any front-end can
//! draw the same way (decision D100).
//!
//! A front-end asks for a panel by name (a [`Show`]) and gets a [`Panel`]:
//! headed sections of entries, each with what can be done about it. It
//! never needs to know what a panel is about to draw it. A choice either
//! carries the commands that do it, or opens another panel with the next
//! question ("from which scrap?", "which way?"), so the questions and
//! their order are decided here, in one place.

mod gear;
mod make;
mod you;

use nighthawk_sim::{ItemPath, Picks, Place, Pos, World};
use serde::{Deserialize, Serialize};

use crate::making::Question;
use crate::scene::Choice;

/// Which panel to show. It comes from outside the program, so whatever
/// numbers it holds must give a sensible answer, never a crash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    /// What you wear and carry, and what you can do with each thing.
    Inventory,
    /// What you wear, and what's at hand to put on.
    Wear,
    /// What lies around you beside what you carry, to move things between
    /// them. What you put down goes to `into`, or by your feet.
    Around { into: Option<Place> },
    /// What you know how to make.
    Crafting,
    /// What you know how to build.
    Building,
    /// How your body is doing against what's around you.
    You,
    /// Where to find what your crafts use.
    Ingredients,
    /// Which pocket to move this item to.
    Move(ItemPath),
    /// What to make something from.
    From(Question),
    /// Which way to build something, made from `picks`.
    Where { construction: u16, picks: Picks },
}

/// A panel: a title and headed sections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Panel {
    pub title: String,
    /// Something about the whole panel, like how much you carry in all.
    pub note: Option<String>,
    pub sections: Vec<Section>,
    /// The panel to show once something here is done: this one again, or
    /// for a question, the panel that asked it.
    pub then: Show,
}

impl Panel {
    fn new(title: impl Into<String>, then: Show) -> Panel {
        Panel {
            title: title.into(),
            note: None,
            sections: Vec::new(),
            then,
        }
    }
}

/// Part of a panel, under a heading. What doesn't apply is left empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Section {
    pub heading: String,
    /// A few words beside the heading, like how full a pocket is.
    pub note: Option<String>,
    /// Sentences, for a section that explains rather than lists.
    pub facts: Vec<String>,
    /// What can be done about the section as a whole.
    pub choices: Vec<Choice>,
    pub entries: Vec<Entry>,
    /// What to say when there are no entries, like "Nothing here."
    pub empty: Option<String>,
}

impl Section {
    fn new(heading: impl Into<String>) -> Section {
        Section {
            heading: heading.into(),
            ..Section::default()
        }
    }
}

/// One thing in a list: what it is, and what you can do with it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub name: String,
    /// What it is, for a picture, if it's something with one.
    pub thing: Option<Thing>,
    /// A few words beside the name, like a cell's charge.
    pub note: Option<String>,
    /// Why nothing can be done with it now.
    pub blocked: Option<String>,
    /// More about it, a sentence each, for when it's opened.
    pub facts: Vec<String>,
    /// Its description, from `data/`.
    pub about: String,
    /// The tile it's about, if it's about one, so a map can mark it.
    pub at: Option<Pos>,
    pub choices: Vec<Choice>,
}

/// What an entry is, by content id. A front-end picks the picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Thing {
    pub kind: Kind,
    pub id: String,
    /// What it's made of, if that's settled.
    pub material: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Structure,
    Furniture,
    Item,
    Cable,
}

/// The panel `show` asks for, as things stand in `world`.
pub fn panel(world: &World, show: Show) -> Panel {
    match show {
        Show::Inventory => gear::inventory(world),
        Show::Wear => gear::wear(world),
        Show::Around { into } => gear::around(world, into),
        Show::Move(path) => gear::pockets_for(world, path),
        Show::Crafting => make::crafting(world),
        Show::Building => make::building(world),
        Show::From(question) => make::from_what(world, question),
        Show::Where {
            construction,
            picks,
        } => make::which_way(world, construction, picks),
        Show::You => you::you(world),
        Show::Ingredients => you::ingredients_seen(world),
    }
}

#[cfg(test)]
mod tests;
