//! Where to find what the crafts you know use (decision D72): what you've
//! seen that can be smashed or taken apart for each ingredient, and the
//! crafts you know that make it.

use std::collections::HashSet;

use nighthawk_sim::{Use, World};

use crate::describe::{item_name, made_name, use_text};

/// Every different thing the crafts you know use, in the order they
/// first appear: each item, with the material tag it asks for, if any.
pub fn ingredients(world: &World) -> Vec<Use> {
    let mut found: Vec<Use> = Vec::new();
    for number in world.known_crafts() {
        for used in &world.content().crafts()[usize::from(number)].uses {
            let same = |u: &Use| u.item == used.item && u.tag == used.tag;
            if !found.iter().any(same) {
                found.push(used.clone());
            }
        }
    }
    found
}

/// The kinds of structure and furniture you remember seeing anywhere.
pub struct Seen {
    structures: HashSet<u16>,
    furniture: HashSet<u16>,
}

pub fn seen(world: &World) -> Seen {
    let mut seen = Seen {
        structures: HashSet::new(),
        furniture: HashSet::new(),
    };
    for remembered in world.map().positions().filter_map(|p| world.remembered(p)) {
        seen.structures.insert(remembered.structure);
        seen.furniture.extend(remembered.furniture);
    }
    seen
}

/// "metal scrap" or "rag": an ingredient with no count.
pub fn ingredient_name(world: &World, used: &Use) -> String {
    let tag = used.tag.as_ref().map_or(String::new(), |t| format!("{t} "));
    format!("{tag}{}", item_name(world, &used.item))
}

/// Whether a recipe that gives `item` of `material` (if it says) gives
/// what `used` asks for.
fn gives_it(world: &World, used: &Use, item: &str, material: Option<&str>) -> bool {
    let Some(tag) = &used.tag else {
        return item == used.item;
    };
    let tagged = |m: &str| {
        let found = world.content().materials().iter().find(|x| x.id == m);
        found.is_some_and(|x| x.tags.contains(tag))
    };
    item == used.item && material.is_some_and(tagged)
}

/// The name of what a recipe works on, if you've seen one: its furniture,
/// or else the structure it starts from.
fn seen_target(world: &World, seen: &Seen, recipe: &nighthawk_sim::Recipe) -> Option<String> {
    let content = world.content();
    if let Some(id) = &recipe.furniture {
        let kind = content.furniture().iter().position(|f| &f.id == id)?;
        let kind16 = u16::try_from(kind).ok()?;
        return seen
            .furniture
            .contains(&kind16)
            .then(|| content.furniture()[kind].name.clone());
    }
    let id = recipe.from.as_deref()?;
    let kind = world.structures().iter().position(|s| s.id == id)?;
    let kind16 = u16::try_from(kind).ok()?;
    seen.structures
        .contains(&kind16)
        .then(|| world.structures()[kind].name.clone())
}

/// The ways you know of to get `used`: for each action, what you've seen
/// that it gives it from ("Smash: locker, bunk"); then the crafts you
/// know that make it.
pub fn sources(world: &World, seen: &Seen, used: &Use) -> Vec<String> {
    let mut by_action: Vec<(String, Vec<String>)> = Vec::new();
    for recipe in world.content().recipes() {
        let gives = |g: &nighthawk_sim::Give| gives_it(world, used, &g.item, g.material.as_deref());
        if !recipe.gives.iter().any(gives) {
            continue;
        }
        let Some(target) = seen_target(world, seen, recipe) else {
            continue;
        };
        let action = world
            .content()
            .actions()
            .iter()
            .find(|a| a.id == recipe.action);
        let action = action.map_or(recipe.action.clone(), |a| a.name.clone());
        match by_action.iter_mut().find(|(name, _)| *name == action) {
            Some((_, targets)) if !targets.contains(&target) => targets.push(target),
            Some(_) => {}
            None => by_action.push((action, vec![target])),
        }
    }
    let mut lines: Vec<String> = by_action
        .into_iter()
        .map(|(action, targets)| format!("{action}: {}", targets.join(", ")))
        .collect();
    lines.extend(made_by(world, used));
    lines
}

/// "Craft: 2 × rag from 1 fabric scrap", for each craft you know that
/// makes `used`.
fn made_by(world: &World, used: &Use) -> Vec<String> {
    let crafts = world.known_crafts().into_iter();
    let crafts = crafts.map(|n| &world.content().crafts()[usize::from(n)]);
    crafts
        .filter(|c| c.makes == used.item && used.tag.is_none())
        .map(|c| {
            let uses: Vec<String> = c.uses.iter().map(|u| use_text(world, u)).collect();
            format!(
                "Craft: {} from {}",
                made_name(world, &c.makes, c.count),
                uses.join(", ")
            )
        })
        .collect()
}
