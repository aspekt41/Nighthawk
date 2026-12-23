//! The panels that explain: how your body is doing, and where to find
//! what your crafts use.

use nighthawk_sim::World;

use super::{Panel, Section, Show};
use crate::describe::capitalised;
use crate::ingredients::{ingredient_name, ingredients, seen, sources};
use crate::needs;
use crate::scene;

/// Each need: where its meter stands, which way it's going, and why.
pub fn you(world: &World) -> Panel {
    let meters = scene::meters(world);
    let sections = needs::needs(world).map(|need| {
        let meter = meters.iter().find(|m| m.id == need.id);
        let heading = meter.map(|m| format!("{} {}%", m.label, m.percent));
        Section {
            note: Some(need.trend),
            facts: need.facts,
            ..Section::new(heading.unwrap_or_default())
        }
    });
    Panel {
        note: Some(needs::slower(&world.body_status())),
        sections: sections.into(),
        ..Panel::new("You", Show::You)
    }
}

/// Everything the crafts you know use, and where you've seen it (D72).
pub fn ingredients_seen(world: &World) -> Panel {
    let seen = seen(world);
    let sections: Vec<Section> = ingredients(world)
        .iter()
        .map(|used| {
            let found = sources(world, &seen, used);
            let none = found.is_empty();
            Section {
                facts: found,
                empty: none.then(|| "You haven't seen where to get this yet.".into()),
                ..Section::new(capitalised(&ingredient_name(world, used)))
            }
        })
        .collect();
    let note = match sections.is_empty() {
        true => "You don't know how to make anything yet. Pick things up, and ideas will come.",
        false => "Where you've seen what your crafts use.",
    };
    Panel {
        note: Some(note.into()),
        sections,
        ..Panel::new("Ingredients", Show::Ingredients)
    }
}
