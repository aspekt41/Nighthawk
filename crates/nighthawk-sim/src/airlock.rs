//! Airlocks: pressure doors that cycle each other (decisions D65, D69).
//!
//! A pressure door's breach interlock won't let it open between a space
//! venting to space and more than its `interlock_tiles` of air (D65). An
//! airlock is two such doors around a small chamber, and it *cycles*:
//! when opening one would be held only because its partner is open, the
//! partner shuts first, by its own closing recipe, and then this one opens.
//! So you can always get back through, from either side, whichever door
//! was left open.
//!
//! The partners aren't linked by name or number: they're the other open
//! doors in the spaces on either side of this one, that some recipe shuts
//! into a pressure door. That needs no ids in the map, and it finds the
//! other door of any airlock the way the air itself does.

use crate::action::Action;
use crate::map::Map;
use crate::pos::Pos;
use crate::recipe::Recipe;
use crate::space::{Space, Survey};
use crate::world::World;

/// The door's breach interlock limit, if `action` follows a recipe that
/// would open the pressure door at `at`: turn it into something you can
/// walk through, and air with you.
pub(crate) fn opening_limit(world: &World, at: Pos, action: &Action) -> Option<u32> {
    let limit = world.structure_at(at)?.interlock_tiles?;
    let recipe = world.recipe_for(&action.id, at)?;
    let opens = recipe
        .to
        .as_deref()
        .and_then(|id| structure_named(world, id));
    opens.is_some_and(|s| s.walkable).then_some(limit)
}

fn structure_named<'a>(world: &'a World, id: &str) -> Option<&'a crate::structure::Structure> {
    world.structures().iter().find(|s| s.id == id)
}

/// Whether opening the door at `at` would bleed a breach into more air
/// than `limit` tiles: a space on one side of it is venting, and a
/// *different* side holds more than that.
pub(crate) fn bleeds(survey: &Survey, at: Pos, limit: u32) -> bool {
    let sides: Vec<Space> = survey.beside(at).into_iter().map(|(_, s)| s).collect();
    sides.iter().enumerate().any(|(i, side)| {
        let too_big = |(j, other): (usize, &Space)| j != i && other.tiles > limit;
        side.is_venting() && sides.iter().enumerate().any(too_big)
    })
}

/// The open doors that would shut, each with its closing recipe, so the
/// door at `at` can open without bleeding (D69): every other open tile in
/// a space beside it that a recipe turns into a pressure door, with
/// nobody, no furniture and nothing lying in it. Empty if shutting all of
/// them still wouldn't do (or there are none).
pub(crate) fn partners_to_shut(world: &World, at: Pos, limit: u32) -> Vec<(Pos, Recipe)> {
    let survey = world.map().survey();
    let partners: Vec<(Pos, Recipe)> = world
        .map()
        .positions()
        .filter(|&p| p != at && survey.in_space_beside(at, p) && is_clear(world, p))
        .filter_map(|p| closing_recipe(world, p).map(|r| (p, r.clone())))
        .collect();
    let mut shut = world.map().clone();
    for (p, recipe) in &partners {
        place_result(world, &mut shut, *p, recipe);
    }
    if partners.is_empty() || bleeds(&shut.survey(), at, limit) {
        return Vec::new();
    }
    partners
}

/// Whether nothing is in the way of shutting the door at `p`.
fn is_clear(world: &World, p: Pos) -> bool {
    p != world.player() && world.items_at(p).next().is_none() && world.furniture_at(p).is_none()
}

/// A recipe that turns the tile at `p` into a pressure door, if there is
/// one: an open airlock door's closing recipe.
fn closing_recipe(world: &World, p: Pos) -> Option<&Recipe> {
    let here = world.structure_at(p)?.id.as_str();
    world.content().recipes().iter().find(|r| {
        let to = r.to.as_deref().and_then(|id| structure_named(world, id));
        r.from.as_deref() == Some(here) && to.is_some_and(|s| s.interlock_tiles.is_some())
    })
}

/// Puts `recipe`'s result at `p` on `map`, as if it had been followed.
fn place_result(world: &World, map: &mut Map, p: Pos, recipe: &Recipe) {
    let to = recipe.to.as_deref().unwrap_or_default();
    let index = world.structures().iter().position(|s| s.id == to);
    if let Some(index) = index.and_then(|i| u16::try_from(i).ok()) {
        map.place(p, index, world.structures()[usize::from(index)].tile());
    }
}

/// Whether doing action number `action` to the door at `at` would cycle
/// its airlock: shut its partner first (D69). The interact menu says so.
pub fn cycles_first(world: &World, at: Pos, action: u16) -> bool {
    let Some(rule) = world.content().actions().get(usize::from(action)) else {
        return false;
    };
    let Some(limit) = opening_limit(world, at, rule) else {
        return false;
    };
    bleeds(&world.map().survey(), at, limit) && !partners_to_shut(world, at, limit).is_empty()
}
