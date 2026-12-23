//! The panels about your things: what you carry, what you wear, and
//! moving things about.

use nighthawk_sim::{
    Blocked, Command, DROP_SECONDS, Dress, Gear, Item, ItemAt, ItemPath, POCKET_SECONDS,
    PUT_ON_SECONDS, Place, PowerAct, RELOAD_SECONDS, STORE_SECONDS, SWITCH_SECONDS,
    TAKE_OFF_SECONDS, TAKE_SECONDS, UNLOAD_SECONDS, World,
};

use super::{Entry, Kind, Panel, Section, Show, Thing};
use crate::describe::{
    capitalised, item_facts, kilograms, place, pocket_fill, pockets_to_move_to, power_text, slot_of,
};
use crate::hauling::{destination, last_first, place_name, pockets, stack_name};
use crate::scene::{Choice, Does};
use crate::text;

/// What you wear, then each pocket and what's in it.
pub fn inventory(world: &World) -> Panel {
    let ctx = world.item_context();
    let mass: u64 = world.worn().iter().map(|item| ctx.mass_g(item)).sum();
    let held = pockets(world).into_iter().map(|((worn, pocket), stacks)| {
        let entries = stacks.iter().map(|stack| carried(world, stack)).collect();
        pocket_section(world, worn, pocket, entries)
    });
    Panel {
        note: Some(format!("Carrying {} in all.", kilograms(mass))),
        sections: std::iter::once(wearing(world)).chain(held).collect(),
        ..Panel::new("Inventory", Show::Inventory)
    }
}

/// What you wear, then what's at hand to put on.
pub fn wear(world: &World) -> Panel {
    let at_hand = world.wearables_at_hand().into_iter();
    let entries = at_hand.map(|(at, item)| Entry {
        note: Some(format!("{}, {}", slot_of(world, item), place(world, at))),
        choices: vec![put_on(world, at)],
        ..entry(world, item, 1)
    });
    let to_put_on = Section {
        entries: entries.collect(),
        empty: Some("Nothing at hand to put on.".into()),
        ..Section::new("To put on")
    };
    Panel {
        sections: vec![wearing(world), to_put_on],
        ..Panel::new("Wear", Show::Wear)
    }
}

/// The places around you and what's in them, then your pockets. `into`
/// is where things from your pockets go.
pub fn around(world: &World, into: Option<Place>) -> Panel {
    let places = world.nearby();
    // Only a place that's still beside you will do; else your own floor.
    let into = into
        .filter(|&to| places.iter().any(|p| p.into == to))
        .unwrap_or(Place::Floor(world.player()));
    let mut sections = Vec::new();
    for found in &places {
        let first = |at| found.items.iter().find(|(a, _)| *a == at).map(|(_, i)| *i);
        let stacks = crate::describe::stacks(&found.items);
        let entries = stacks.iter().filter_map(|stack| {
            let blocked = world.take_blocked(*stack.last()?).map(reason);
            let choices = one_or_all(stack, "Take", TAKE_SECONDS, blocked, Command::Take);
            Some(Entry {
                choices,
                ..entry(world, first(stack[0])?, stack.len())
            })
        });
        let here = found.into == into;
        sections.push(Section {
            note: here.then(|| "what you put down goes here".into()),
            choices: if here {
                Vec::new()
            } else {
                vec![Choice::opens(
                    "Put things here",
                    Show::Around {
                        into: Some(found.into),
                    },
                )]
            },
            entries: entries.collect(),
            empty: Some("Nothing here.".into()),
            ..Section::new(place_name(world, found.into))
        });
    }
    let held = pockets(world).into_iter().map(|((worn, pocket), stacks)| {
        let entries = stacks.iter().filter_map(|stack| {
            let last = *stack.last()?;
            let blocked = blocked_into(world, last, into).map(reason);
            let store = |item| Command::Store { item, into };
            Some(Entry {
                choices: one_or_all(stack, "Put down", store_seconds(into), blocked, store),
                ..entry(world, item_at(world, last)?, stack.len())
            })
        });
        pocket_section(world, worn, pocket, entries.collect())
    });
    sections.extend(held);
    Panel {
        note: Some(format!(
            "What you put down goes to {}.",
            destination(world, into)
        )),
        sections,
        ..Panel::new("Move things", Show::Around { into: Some(into) })
    }
}

/// Which of your other pockets to move the item at `path` to.
pub fn pockets_for(world: &World, path: ItemPath) -> Panel {
    let Some(item) = item_at(world, path) else {
        return Panel {
            note: Some("You aren't carrying that any more.".into()),
            ..Panel::new("Move", Show::Inventory)
        };
    };
    let places = pockets_to_move_to(world, path).into_iter();
    let choices = places.map(|(worn, pocket)| {
        let wearing = &world.worn()[worn];
        let kind = &world.item_types()[usize::from(wearing.kind)].pockets()[pocket];
        Choice {
            note: Some(pocket_fill(world, kind, &wearing.pockets[pocket])),
            blocked: world.pocket_blocked(path, worn, pocket).map(reason),
            ..Choice::free(
                pocket_heading(world, worn, pocket),
                Some(POCKET_SECONDS),
                Command::Store {
                    item: path,
                    into: Place::Pocket { worn, pocket },
                },
            )
        }
    });
    let choices: Vec<Choice> = choices.collect();
    let none = choices.is_empty();
    Panel {
        note: none.then(|| "You have no other pocket.".into()),
        sections: vec![Section {
            choices,
            ..Section::default()
        }],
        ..Panel::new(
            format!("Move the {} to", text::item_name(world, item.id())),
            Show::Inventory,
        )
    }
}

/// What you're wearing, with taking it off and its cell or canister.
fn wearing(world: &World) -> Section {
    let worn = world.worn().iter().enumerate().map(|(i, item)| {
        let off = Choice::free(
            "Take it off",
            Some(TAKE_OFF_SECONDS),
            Command::Dress(Dress::TakeOff(i)),
        );
        let slot = std::iter::once(slot_of(world, item));
        let notes: Vec<String> = slot.chain(power_text(world, item)).collect();
        Entry {
            note: Some(notes.join(", ")),
            choices: [vec![off], power(world, Gear::Worn(i), item)].concat(),
            ..entry(world, item, 1)
        }
    });
    Section {
        entries: worn.collect(),
        empty: Some("Nothing.".into()),
        ..Section::new("Wearing")
    }
}

fn pocket_section(world: &World, worn: usize, pocket: usize, entries: Vec<Entry>) -> Section {
    let wearing = &world.worn()[worn];
    let kind = &world.item_types()[usize::from(wearing.kind)].pockets()[pocket];
    Section {
        note: Some(pocket_fill(world, kind, &wearing.pockets[pocket])),
        entries,
        empty: Some("Empty.".into()),
        ..Section::new(pocket_heading(world, worn, pocket))
    }
}

/// "Jumpsuit: chest pocket".
fn pocket_heading(world: &World, worn: usize, pocket: usize) -> String {
    let kind = &world.item_types()[usize::from(world.worn()[worn].kind)];
    let pocket = text::pocket_name(world, worn, pocket);
    format!("{}: {pocket}", capitalised(&kind.name))
}

/// `count` of `item`, with everything there is to know about one.
fn entry(world: &World, item: &Item, count: usize) -> Entry {
    let kind = &world.item_types()[usize::from(item.kind)];
    let material = world.materials().get(usize::from(item.material));
    Entry {
        name: capitalised(&stack_name(world, item, count)),
        thing: Some(Thing {
            kind: Kind::Item,
            id: kind.id.clone(),
            material: material.map(|m| m.id.clone()),
        }),
        note: power_text(world, item),
        facts: item_facts(world, item),
        about: kind.description.clone(),
        ..Entry::default()
    }
}

/// A stack in a pocket, with everything you can do with one of it: only
/// what applies to a thing like this.
fn carried(world: &World, stack: &[ItemPath]) -> Entry {
    // The last of the stack, so taking it away leaves the rest in place.
    let Some((path, item)) = stack
        .last()
        .and_then(|&path| Some((path, item_at(world, path)?)))
    else {
        return Entry::default();
    };
    let kind = &world.item_types()[usize::from(item.kind)];
    let mut choices = Vec::new();
    if kind.wear.is_some() {
        choices.push(put_on(world, ItemAt::Carried(path)));
    }
    choices.extend(power(world, Gear::Carried(path), item));
    choices.extend(one_or_all(stack, "Drop", DROP_SECONDS, None, Command::Drop));
    choices.extend(world.containers_in_reach().into_iter().map(|at| {
        let into = Place::Furniture(at);
        Choice {
            blocked: world.store_blocked(path, at).map(reason),
            ..Choice::free(
                format!("Put in {}", destination(world, into)),
                Some(STORE_SECONDS),
                Command::Store { item: path, into },
            )
        }
    }));
    if !pockets_to_move_to(world, path).is_empty() {
        choices.push(Choice::opens("Move to another pocket", Show::Move(path)));
    }
    Entry {
        choices,
        ..entry(world, item, stack.len())
    }
}

fn put_on(world: &World, at: ItemAt) -> Choice {
    let blocked = world.put_on_blocked(at);
    Choice {
        blocked: blocked.map(|b| text::cannot_dress_text(Some(world), b)),
        ..Choice::free(
            "Put it on",
            Some(PUT_ON_SECONDS),
            Command::Dress(Dress::PutOn(at)),
        )
    }
}

/// Loading, unloading and switching `gear`, whichever it's made for.
fn power(world: &World, gear: Gear, item: &Item) -> Vec<Choice> {
    let kind = &world.item_types()[usize::from(item.kind)];
    let mut acts = Vec::new();
    if kind.light > 0 && kind.power.is_some() {
        let label = if item.on { "Switch off" } else { "Switch on" };
        acts.push((label, PowerAct::Switch, SWITCH_SECONDS));
    }
    let slot = match (&kind.power, kind.air()) {
        (Some(_), _) => Some(("Load the fullest cell", "Take the cell out")),
        (None, Some(_)) => Some(("Load the fullest canister", "Take the canister out")),
        (None, None) => None,
    };
    if let Some((load, unload)) = slot {
        acts.push((load, PowerAct::Reload, RELOAD_SECONDS));
        acts.push((unload, PowerAct::Unload, UNLOAD_SECONDS));
    }
    let choices = acts.into_iter().map(|(label, act, seconds)| {
        let blocked = world.power_blocked(gear, act);
        Choice {
            blocked: blocked.map(|b| text::cannot_power_text(b).to_string()),
            ..Choice::free(label, Some(seconds), Command::Power { item: gear, act })
        }
    });
    choices.collect()
}

/// Doing something to one of a stack, and to all of it if there's more
/// than one: `command` for each, the last first, so the places of the
/// rest stay right.
fn one_or_all<T: Copy>(
    stack: &[T],
    label: &str,
    seconds: u64,
    blocked: Option<String>,
    command: impl Fn(T) -> Command,
) -> Vec<Choice> {
    let choice = |label: String, all: bool| {
        let commands: Vec<Command> = last_first(stack, all).map(&command).collect();
        let takes = seconds * u64::try_from(commands.len()).unwrap_or(1);
        Choice {
            blocked: blocked.clone(),
            does: Does::Commands(commands),
            ..Choice::free(label, Some(takes), Command::Wait)
        }
    };
    match stack.len() {
        0 | 1 => vec![choice(label.into(), false)],
        n => vec![
            choice(format!("{label} one"), false),
            choice(format!("{label} all {n}"), true),
        ],
    }
}

/// The carried item at `path`, if there is one.
fn item_at(world: &World, path: ItemPath) -> Option<&Item> {
    let pocket = world.worn().get(path.worn)?.pockets.get(path.pocket)?;
    pocket.get(path.index)
}

fn blocked_into(world: &World, path: ItemPath, into: Place) -> Option<Blocked> {
    match into {
        Place::Furniture(at) => world.store_blocked(path, at),
        Place::Floor(at) => world.drop_blocked(path, at),
        Place::Pocket { worn, pocket } => world.pocket_blocked(path, worn, pocket),
    }
}

fn store_seconds(into: Place) -> u64 {
    match into {
        Place::Floor(_) => DROP_SECONDS,
        _ => STORE_SECONDS,
    }
}

/// Why something doesn't go somewhere: nearly always that it's full.
fn reason(blocked: Blocked) -> String {
    match blocked {
        Blocked::Full => "It doesn't fit.".into(),
        other => text::cannot_store_text(other),
    }
}
