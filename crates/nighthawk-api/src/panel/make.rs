//! The panels for crafting and building, and the questions they ask.

use nighthawk_sim::{Blocked, Builds, Command, Dir, Picks, World};

use super::{Entry, Kind, Panel, Section, Show, Thing};
use crate::describe::{capitalised, duration, made_name, tile_name, way_to};
use crate::making::{self, Facts, Making, Next, Question};
use crate::scene::{Choice, Does};
use crate::text;

/// What you know how to make, what you can make now first.
pub fn crafting(world: &World) -> Panel {
    let known = world.known_crafts().into_iter();
    let entries = known.map(|number| craft(world, number)).collect();
    let title = match world.workbench() {
        Some(bench) => format!("Crafting at the {}", bench.name),
        None => "Crafting".into(),
    };
    Panel {
        sections: ready_or_not(entries, "You can make now", "Not yet"),
        note: world.known_crafts().is_empty().then(|| {
            "You don't know how to make anything yet. Pick things up, and ideas will come.".into()
        }),
        ..Panel::new(title, Show::Crafting)
    }
}

/// What you know how to build, what you have everything for first.
pub fn building(world: &World) -> Panel {
    let known = world.known_constructions().into_iter();
    let entries = known.map(|number| construction(world, number)).collect();
    Panel {
        sections: ready_or_not(entries, "You can build now", "Not yet"),
        note: world.known_constructions().is_empty().then(|| {
            "You don't know how to build anything yet. Pick things up, and ideas will come.".into()
        }),
        ..Panel::new("Building", Show::Building)
    }
}

/// Entries under one heading if they can be done now, another if not.
fn ready_or_not(entries: Vec<Entry>, ready: &str, not: &str) -> Vec<Section> {
    let (blocked, can): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| e.blocked.is_some());
    [(ready, can), (not, blocked)]
        .into_iter()
        .filter(|(_, entries)| !entries.is_empty())
        .map(|(heading, entries)| Section {
            entries,
            ..Section::new(heading)
        })
        .collect()
}

fn craft(world: &World, number: u16) -> Entry {
    let craft = &world.content().crafts()[usize::from(number)];
    let thing = making::made_kind(world, number).map(|kind| Thing {
        kind: Kind::Item,
        id: kind.id.clone(),
        material: None,
    });
    let make = Choice {
        uses: Some(making::uses_text(world, &craft.uses)).filter(|u| !u.is_empty()),
        takes: Some(duration(world.craft_seconds(craft))),
        ..Choice::free("Make", None, Command::Wait)
    };
    known(
        capitalised(&made_name(world, &craft.makes, craft.count)),
        thing,
        make,
        world.craft_blocked(number),
        making::craft_facts(world, number),
        (world, Making::Craft(number)),
    )
}

fn construction(world: &World, number: u16) -> Entry {
    let construction = &world.content().constructions()[usize::from(number)];
    let (kind, id) = match construction.builds() {
        Builds::Structure(id) => (Kind::Structure, id),
        Builds::Furniture(id) => (Kind::Furniture, id),
        Builds::Cable(id) => (Kind::Cable, id),
    };
    let build = Choice {
        uses: Some(making::uses_text(world, &construction.uses)).filter(|u| !u.is_empty()),
        takes: Some(duration(construction.seconds)),
        ..Choice::free("Build", None, Command::Wait)
    };
    known(
        capitalised(&text::construction_name(world, number)),
        Some(Thing {
            kind,
            id: id.to_string(),
            material: None,
        }),
        build,
        world.build_blocked(number),
        making::build_facts(world, number),
        (world, Making::Build(number)),
    )
}

/// The entry for something you know how to make or build.
fn known(
    name: String,
    thing: Option<Thing>,
    choice: Choice,
    blocked: Option<Blocked>,
    Facts { facts, about }: Facts,
    (world, what): (&World, Making),
) -> Entry {
    let blocked = blocked.map(|b| reason(world, b));
    Entry {
        name,
        thing,
        note: choice.uses.clone(),
        blocked: blocked.clone(),
        facts,
        about,
        at: None,
        choices: vec![Choice {
            blocked,
            does: goes_on(making::start(world, what)),
            ..choice
        }],
    }
}

/// What comes next: a question, which way to build, or just doing it.
fn goes_on(next: Next) -> Does {
    match next {
        Next::Ask(question) => Does::Opens(Show::From(question)),
        Next::Done(Making::Build(construction), picks) => Does::Opens(Show::Where {
            construction,
            picks,
        }),
        Next::Done(Making::Craft(craft), picks) => {
            Does::Commands(vec![Command::CraftWith { craft, picks }])
        }
    }
}

fn reason(world: &World, blocked: Blocked) -> String {
    text::blocked_reason(blocked, u16::MAX, Some(world))
}

/// The panel a question belongs to.
fn asked_from(making: Making) -> Show {
    match making {
        Making::Craft(_) => Show::Crafting,
        Making::Build(_) => Show::Building,
    }
}

/// Asks which of the things at hand to use for one row.
pub fn from_what(world: &World, question: Question) -> Panel {
    let options = making::options(world, question).into_iter();
    let choices = options.map(|(item, count)| Choice {
        note: Some(format!("{count} at hand")),
        does: goes_on(making::answer(world, question, Some(item))),
        ..Choice::free(
            capitalised(&text::item_name(world, item)),
            None,
            Command::Wait,
        )
    });
    let choices: Vec<Choice> = choices.collect();
    let none = choices.is_empty();
    let title = making::asks(world, question).unwrap_or_else(|| "Made from what?".into());
    Panel {
        note: none.then(|| "Nothing at hand would do.".into()),
        sections: vec![Section {
            choices,
            ..Section::default()
        }],
        ..Panel::new(title, asked_from(question.making))
    }
}

/// Asks which way to build construction number `number`: the tiles beside
/// you where it can go, then why it can't go on the others.
pub fn which_way(world: &World, number: u16, picks: Picks) -> Panel {
    let me = world.player();
    let ways = Dir::ALL.map(|dir| me.step(dir)).into_iter();
    let ways = ways.filter(|&at| world.map().in_bounds(at) && world.is_visible(at));
    let entries = ways.map(|at| {
        let blocked = world.build_blocked_at_picked(number, at, &picks);
        let tile = world.map().get(at).unwrap_or_default();
        let blocked = blocked.map(|b| reason(world, b));
        let way = capitalised(way_to(world, at));
        let build = Choice {
            blocked: blocked.clone(),
            ..Choice::free(
                format!("{way}: {}", tile_name(world, at, tile).to_lowercase()),
                None,
                Command::BuildWith {
                    construction: number,
                    at,
                    picks,
                },
            )
        };
        Entry {
            name: way,
            blocked,
            at: Some(at),
            choices: vec![build],
            ..Entry::default()
        }
    });
    let name = text::construction_name(world, number);
    // `get`, since the number can come from outside the program.
    let builds = world.content().constructions().get(usize::from(number));
    Panel {
        note: builds.map(|c| format!("It takes {}.", duration(c.seconds))),
        sections: ready_or_not(entries.collect(), "It can go", "It can't go"),
        ..Panel::new(format!("Build the {name} which way?"), Show::Building)
    }
}
