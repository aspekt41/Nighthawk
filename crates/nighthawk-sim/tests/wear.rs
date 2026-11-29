//! Wear and maintenance with the shipped content (M4.2, decision D89):
//! what runs wears, a soldering iron keeps a light going, and a broken one
//! needs a part as well.

mod common;

use nighthawk_sim::{CONDITION_FULL, Command, Event, Part, Pos, World};

/// A dark room with a running emergency generator `G` and an emergency
/// light `l` in its top wall, wired together, and at the player's feet a
/// charged soldering iron and a glass lens, picked up. The light starts at
/// `light_condition`.
///
/// ```text
/// #G#l#
/// #.@.#
/// #####
/// ```
fn lit_room(light_condition: u32) -> World {
    let rows = ["#G#l#", "#.@.#", "#####"];
    let json = format!(
        r##"{{ "id": "w", "name": "W", "player_wears": [ {{ "item": "jumpsuit" }} ],
             "legend": {{ "#": "bulkhead", ".": "deck_plating", "G": "emergency_generator",
                          "l": "circuit_light",
                          "@": {{ "structure": "deck_plating", "items": [
                              {{ "item": "soldering_iron", "charge_percent": 100 }},
                              {{ "item": "glass_lens" }} ] }} }},
             "wiring_legend": {{ "=": "cable" }},
             "decks": [ {{ "rows": {rows:?}, "wiring": [" ===", ""] }} ] }}"##
    );
    let world = World::new(common::parse(&json), 1);
    // A save is the only way into a world's state from outside the sim:
    // set the light's condition there. The light is the map's only
    // structure with a condition worth changing, and its tile comes after
    // the generator's (the generator wears too, but is new).
    let text = nighthawk_sim::save_to_string(&world);
    let mut world = nighthawk_sim::load_from_str(&with_light_at(&text, light_condition)).unwrap();
    let here = world.player();
    let pick_up = world.content().action_index("pick_up").unwrap();
    world.apply(Command::Interact {
        at: here,
        action: pick_up,
    });
    world
}

/// The save `text` with the condition of the light, tile (3, 0) of a map 5
/// wide, set to `condition`: the fourth number in the map's list of
/// structure conditions.
fn with_light_at(text: &str, condition: u32) -> String {
    let start = text.find("\"condition\": [").expect("the map's conditions");
    let mut lines: Vec<String> = text[start..].lines().map(str::to_string).collect();
    lines[4] = lines[4].replace("1000000000", &condition.to_string());
    format!("{}{}", &text[..start], lines.join("\n"))
}

const LIGHT: Pos = Pos::new(3, 0, 0);

#[test]
fn a_lit_emergency_light_wears_and_a_soldering_iron_puts_it_right() {
    let mut world = lit_room(CONDITION_FULL);
    let light = Part::Structure(LIGHT);
    for _ in 0..120 {
        world.apply(Command::Wait);
    }
    let worn = world.condition(light);
    assert!(worn < CONDITION_FULL, "ten minutes lit wears it a little");
    assert!(
        world.condition(Part::Cable(LIGHT)) < CONDITION_FULL,
        "and its cable"
    );
    let maintain = world.content().action_index("maintain").unwrap();
    let events = world.apply(Command::Interact {
        at: LIGHT,
        action: maintain,
    });
    assert!(
        events.iter().any(|e| matches!(
            e,
            Event::Maintained {
                repaired: false,
                ..
            }
        )),
        "{events:?}"
    );
    assert_eq!(world.condition(light), CONDITION_FULL);
}

#[test]
fn a_broken_emergency_light_is_dark_until_repaired_with_a_lens() {
    let mut world = lit_room(0);
    assert!(world.is_unpowered(LIGHT), "broken, it's dark");
    let maintain = world.content().action_index("maintain").unwrap();
    let events = world.apply(Command::Interact {
        at: LIGHT,
        action: maintain,
    });
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Maintained { repaired: true, .. })),
        "{events:?}"
    );
    assert!(!world.is_unpowered(LIGHT), "lit again");
    let lens = world.content().item_type_index("glass_lens").unwrap();
    assert_eq!(world.carried_count(lens), 0, "the lens went into it");
}

#[test]
fn at_the_start_nothing_is_worn() {
    let world = common::start_world(1);
    for p in [Pos::new(33, 10, 0), Pos::new(30, 9, 0)] {
        assert!(world.maintain_target(p).is_none(), "{p:?}");
    }
}
