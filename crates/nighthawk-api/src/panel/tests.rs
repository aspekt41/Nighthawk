//! Plays the panels the way a front-end does: ask for one, choose
//! something on it, and see what the game or the next panel says.

use super::*;
use crate::content::{data_dir, load_content};
use crate::scene::Does;
use nighthawk_sim::{Command, GameRng, ItemRef, PICK_ROWS, Stream, parse_map};

/// A lit room of the shipped content: you in a jumpsuit, standing on
/// `items`, with a locker to the west and a wall to the north.
///
/// ```text
/// ##E##
/// #L@.#
/// #...#
/// #####
/// ```
fn room(items: &str) -> World {
    let rows = ["##E##", "#L@.#", "#...#", "#####"];
    let json = format!(
        r##"{{ "id": "t", "name": "T", "player_wears": [ {{ "item": "jumpsuit" }} ],
             "legend": {{ "#": "bulkhead", ".": "deck_plating", "E": "emergency_light",
                "L": {{ "structure": "deck_plating", "furniture": "locker" }},
                "@": {{ "structure": "deck_plating", "items": [ {items} ] }} }},
             "decks": [ {{ "rows": {rows:?} }} ] }}"##
    );
    let content = load_content(&data_dir().unwrap()).unwrap();
    World::new(parse_map(&json, &content).unwrap(), 1)
}

/// The same with everything picked up.
fn holding(items: &str) -> World {
    let mut world = room(items);
    let action = world.content().action_index("pick_up").unwrap();
    let at = world.player();
    world.apply(Command::Interact { at, action });
    assert_eq!(world.floor_items().len(), 0, "all picked up");
    world
}

const SCRAP: &str = r#"{ "item": "scrap", "material": "steel", "count": 2 },
                       { "item": "scrap", "material": "copper" }"#;
const PLATES: &str = r#"{ "item": "wrench" },
    { "item": "metal_plate", "material": "steel", "count": 2 },
    { "item": "metal_plate", "material": "aluminium_alloy", "count": 2 },
    { "item": "metal_pipe", "count": 2 }, { "item": "fasteners", "count": 4 }"#;
const AROUND: Show = Show::Around { into: None };

/// Every choice on `panel` whose entry's name or section's heading starts
/// with `on`, or that has neither.
fn choices(panel: &Panel, on: &str) -> Vec<Choice> {
    let sections = panel.sections.iter();
    let whole = sections.clone().filter(|s| s.heading.starts_with(on));
    let entries = sections.flat_map(|s| &s.entries);
    let entries = entries.filter(|e| e.name.starts_with(on));
    whole
        .map(|s| &s.choices)
        .chain(entries.map(|e| &e.choices))
        .flatten()
        .cloned()
        .collect()
}

/// The choice on `show` about `on` with the label `label`.
fn find(world: &World, show: Show, on: &str, label: &str) -> Choice {
    let panel = panel(world, show);
    let all = choices(&panel, on);
    let found = all.iter().find(|c| c.label == label);
    found
        .unwrap_or_else(|| panic!("no {label:?} for {on:?} in {panel:#?}"))
        .clone()
}

/// Chooses it: sends its commands, or returns the panel it opens.
fn choose(world: &mut World, choice: &Choice) -> Option<Show> {
    assert_eq!(choice.blocked, None, "{}", choice.label);
    match &choice.does {
        Does::Opens(show) => Some(*show),
        Does::Commands(commands) => {
            for &command in commands {
                let before = world.seconds();
                world.apply(command);
                assert!(world.seconds() > before, "{command:?} was refused");
            }
            None
        }
    }
}

fn click(world: &mut World, show: Show, on: &str, label: &str) -> Option<Show> {
    let choice = find(world, show, on, label);
    choose(world, &choice)
}

fn names(section: &Section) -> Vec<&str> {
    section.entries.iter().map(|e| e.name.as_str()).collect()
}

#[test]
fn the_inventory_lists_what_you_wear_and_each_pocket_with_its_stacks() {
    let world = holding(SCRAP);
    let shown = panel(&world, Show::Inventory);
    let note = shown.note.as_deref().unwrap();
    assert!(note.starts_with("Carrying "), "{note}");
    let headings: Vec<&str> = shown.sections.iter().map(|s| s.heading.as_str()).collect();
    assert_eq!(headings[0], "Wearing");
    assert!(headings[1].starts_with("Jumpsuit: "), "{headings:?}");
    assert!(names(&shown.sections[0])[0].starts_with("Jumpsuit"));
    let pocket = &shown.sections[1];
    assert_eq!(names(pocket), ["2× scrap (Steel)", "Scrap (Copper)"]);
    assert!(pocket.note.as_deref().unwrap().contains(" L  "));
    let scrap = &pocket.entries[0];
    let thing = scrap.thing.as_ref().unwrap();
    assert_eq!(
        (thing.kind, thing.id.as_str(), thing.material.as_deref()),
        (Kind::Item, "scrap", Some("steel"))
    );
    assert!(scrap.facts[0].starts_with("It weighs"));
    assert!(!scrap.about.is_empty());
    let labels: Vec<&str> = scrap.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Drop one",
            "Drop all 2",
            "Put in the locker, west",
            "Move to another pocket"
        ],
        "only what applies to scrap"
    );
}

#[test]
fn a_stack_is_dropped_whole_or_one_at_a_time() {
    let mut world = holding(SCRAP);
    click(&mut world, Show::Inventory, "2×", "Drop one");
    assert_eq!(world.floor_items().len(), 1);
    let mut world = holding(SCRAP);
    let all = find(&world, Show::Inventory, "2×", "Drop all 2");
    assert_eq!(all.takes.as_deref(), Some("2 s"));
    choose(&mut world, &all);
    assert_eq!(world.floor_items().len(), 2);
    assert!(world.floor_items()[0].item == world.floor_items()[1].item);
}

#[test]
fn an_item_moves_to_a_locker_or_another_pocket() {
    let mut world = holding(SCRAP);
    click(
        &mut world,
        Show::Inventory,
        "Scrap",
        "Put in the locker, west",
    );
    assert_eq!(world.furniture()[0].contents.len(), 1);

    let opened = click(&mut world, Show::Inventory, "2×", "Move to another pocket").unwrap();
    let asking = panel(&world, opened);
    assert_eq!(asking.title, "Move the scrap (Steel) to");
    assert_eq!(asking.then, Show::Inventory);
    let first = asking.sections[0].choices[0].clone();
    assert!(first.label.starts_with("Jumpsuit: "));
    choose(&mut world, &first);
    let held: Vec<usize> = world.worn()[0].pockets.iter().map(Vec::len).collect();
    assert_eq!(held.iter().filter(|&&n| n == 1).count(), 2, "{held:?}");
}

#[test]
fn something_you_no_longer_carry_can_not_be_moved() {
    let world = room("");
    let gone = ItemPath {
        worn: 0,
        pocket: 0,
        index: 0,
    };
    let shown = panel(&world, Show::Move(gone));
    assert!(shown.sections.is_empty());
    assert!(shown.note.unwrap().contains("any more"));
}

#[test]
fn a_lamp_is_loaded_switched_and_unloaded_and_says_why_not() {
    let mut world = holding(
        r#"{ "item": "hand_lamp", "charge_percent": 50 },
           { "item": "power_cell", "charge_percent": 100 }"#,
    );
    let lamp = "Hand lamp";
    click(&mut world, Show::Inventory, lamp, "Load the fullest cell");
    let again = find(&world, Show::Inventory, lamp, "Load the fullest cell");
    assert_eq!(
        again.blocked.as_deref(),
        Some("You carry no fuller cell that fits it.")
    );
    click(&mut world, Show::Inventory, lamp, "Switch on");
    click(&mut world, Show::Inventory, lamp, "Switch off");
    click(&mut world, Show::Inventory, lamp, "Take the cell out");
    for label in ["Take the cell out", "Switch on"] {
        let none = find(&world, Show::Inventory, lamp, label);
        assert_eq!(none.blocked.as_deref(), Some("There's no cell in it."));
    }
}

#[test]
fn clothes_are_put_on_and_taken_off_unless_something_is_in_the_way() {
    let mut world = room(
        r#"{ "item": "deck_shoes" }, { "item": "work_boots" },
           { "item": "rescue_suit", "charge_percent": 100 }"#,
    );
    let shoes = panel(&world, Show::Wear).sections[1].entries[0].clone();
    assert_eq!(shoes.note.as_deref(), Some("feet, on the floor"));
    click(&mut world, Show::Wear, "Deck shoes", "Put it on");
    let boots = find(&world, Show::Wear, "Work boots", "Put it on");
    assert_eq!(
        boots.blocked.as_deref(),
        Some("Take off your deck shoes first.")
    );
    click(&mut world, Show::Wear, "Rescue suit", "Put it on");
    click(
        &mut world,
        Show::Wear,
        "Rescue suit",
        "Take the canister out",
    );
    click(&mut world, Show::Wear, "Deck shoes", "Take it off");
    click(&mut world, Show::Wear, "Work boots", "Put it on");
    let bare = Section {
        entries: Vec::new(),
        ..panel(&world, Show::Wear).sections[0].clone()
    };
    assert_eq!(bare.empty.as_deref(), Some("Nothing."));
}

#[test]
fn a_carried_thing_can_be_put_on_from_the_inventory() {
    let mut world = holding(r#"{ "item": "deck_shoes" }"#);
    click(&mut world, Show::Inventory, "Deck shoes", "Put it on");
    assert_eq!(world.worn().len(), 2);
}

#[test]
fn things_are_taken_and_put_where_you_say() {
    let mut world = room(SCRAP);
    let shown = panel(&world, AROUND);
    assert_eq!(shown.sections[0].heading, "Here");
    assert_eq!(
        shown.note.as_deref(),
        Some("What you put down goes to the floor here.")
    );
    assert_eq!(
        names(&shown.sections[0]),
        ["2× scrap (Steel)", "Scrap (Copper)"]
    );
    assert_eq!(click(&mut world, AROUND, "2×", "Take all 2"), None);
    assert_eq!(world.floor_items().len(), 1);
    // Point it at the locker, and it all goes in there.
    let locker = click(&mut world, AROUND, "Locker, west", "Put things here").unwrap();
    let shown = panel(&world, locker);
    assert_eq!(shown.then, locker, "it stays on the locker");
    click(&mut world, locker, "2×", "Put down all 2");
    assert_eq!(world.furniture()[0].contents.len(), 2);
    click(&mut world, locker, "2×", "Take one");
    // Or at the floor beside you.
    let east = click(&mut world, AROUND, "East", "Put things here").unwrap();
    click(&mut world, east, "Scrap (Steel)", "Put down");
    assert_eq!(world.floor_items().last().unwrap().at.x, 3);
}

#[test]
fn a_place_that_is_not_beside_you_is_not_where_things_go() {
    let world = holding(SCRAP);
    for into in [
        Place::Floor(Pos::new(900, 1, 0)),
        Place::Furniture(world.player()),
        Place::Pocket { worn: 0, pocket: 0 },
    ] {
        let shown = panel(&world, Show::Around { into: Some(into) });
        let feet = Some(Place::Floor(world.player()));
        assert_eq!(shown.then, Show::Around { into: feet });
    }
}

#[test]
fn what_does_not_fit_says_so_and_stays() {
    // Four plates to a trouser pocket's one or two.
    let plates = r#"{ "item": "metal_plate", "material": "steel", "count": 40 }"#;
    let mut world = room(plates);
    while find(&world, AROUND, "", "Take one").blocked.is_none() {
        click(&mut world, AROUND, "", "Take one");
    }
    let full = find(&world, AROUND, "", "Take one");
    assert_eq!(full.blocked.as_deref(), Some("It doesn't fit."));
    assert_eq!(
        reason_for_nothing(&world).as_deref(),
        Some("There's nothing there to put things in.")
    );
}

/// Why something can't go in a pocket that isn't there.
fn reason_for_nothing(world: &World) -> Option<String> {
    let path = ItemPath {
        worn: 9,
        pocket: 9,
        index: 9,
    };
    world
        .pocket_blocked(path, 9, 9)
        .map(crate::text::cannot_store_text)
}

#[test]
fn a_craft_asks_what_to_make_it_from_and_then_makes_it() {
    let mut world = holding(SCRAP);
    let shown = panel(&world, Show::Crafting);
    assert_eq!(shown.sections[0].heading, "You can make now");
    let not_yet = shown.sections.iter().find(|s| s.heading == "Not yet");
    assert!(not_yet.unwrap().entries.iter().all(|e| e.blocked.is_some()));

    let shiv = find(&world, Show::Crafting, "Shiv", "Make");
    assert_eq!(shiv.uses.as_deref(), Some("1 rigid scrap"));
    let question = choose(&mut world, &shiv).unwrap();
    let asking = panel(&world, question);
    assert_eq!(asking.title, "Make shiv from which 1 rigid scrap?");
    assert_eq!(asking.then, Show::Crafting);
    let copper = asking.sections[0].choices[1].clone();
    assert_eq!(copper.label, "Scrap (Copper)");
    assert_eq!(copper.note.as_deref(), Some("1 at hand"));
    choose(&mut world, &copper);
    let inventory = panel(&world, Show::Inventory);
    assert!(names(&inventory.sections[1]).contains(&"Shiv (Copper)"));
}

#[test]
fn building_asks_from_what_and_which_way_and_marks_the_tiles() {
    let mut world = holding(PLATES);
    let wall = find(&world, Show::Building, "Partition wall", "Build");
    let from = choose(&mut world, &wall).unwrap();
    let steel = panel(&world, from).sections[0].choices[0].clone();
    let way = choose(&mut world, &steel).unwrap();
    let asking = panel(&world, way);
    assert_eq!(asking.title, "Build the partition wall which way?");
    assert_eq!(asking.note.as_deref(), Some("It takes 20 min."));
    assert_eq!(asking.then, Show::Building);
    let [can, not] = &asking.sections[..] else {
        panic!("{asking:#?}");
    };
    assert_eq!(names(can), ["East", "South-east", "South", "South-west"]);
    assert_eq!(can.entries[0].at, Some(Pos::new(3, 1, 0)));
    assert!(can.entries[0].choices[0].label.starts_with("East: "));
    assert!(not.entries.iter().all(|e| e.blocked.is_some()));
    choose(&mut world, &can.entries[0].choices[0].clone());
    let built = world.structure_at(Pos::new(3, 1, 0)).unwrap();
    assert_eq!(built.id, "partition_wall");
}

#[test]
fn knowing_nothing_the_lists_say_how_to_learn() {
    let world = room("");
    for show in [Show::Crafting, Show::Building, Show::Ingredients] {
        let shown = panel(&world, show);
        assert!(shown.sections.is_empty());
        assert!(shown.note.unwrap().contains("ideas will come"));
    }
}

#[test]
fn beside_a_workbench_the_crafting_list_says_so() {
    assert_eq!(panel(&room(""), Show::Crafting).title, "Crafting");
    let rows = ["##E##", "#WW@#", "#####"];
    let json = format!(
        r##"{{ "id": "t", "name": "T",
             "legend": {{ "#": "bulkhead", "@": "deck_plating", "E": "emergency_light",
                "W": {{ "structure": "deck_plating", "furniture": "workbench" }} }},
             "decks": [ {{ "rows": {rows:?} }} ] }}"##
    );
    let content = load_content(&data_dir().unwrap()).unwrap();
    let world = World::new(parse_map(&json, &content).unwrap(), 1);
    let title = panel(&world, Show::Crafting).title;
    assert_eq!(title, "Crafting at the workbench");
}

#[test]
fn the_ingredients_say_where_you_have_seen_them() {
    let world = holding(SCRAP);
    let shown = panel(&world, Show::Ingredients);
    let all: Vec<_> = shown.sections.iter().collect();
    let known = all.iter().find(|s| !s.facts.is_empty()).unwrap();
    assert!(known.facts[0].contains(": "), "{known:?}");
    let unknown = all.iter().find(|s| s.facts.is_empty()).unwrap();
    assert!(unknown.empty.as_deref().unwrap().contains("haven't seen"));
}

#[test]
fn the_you_panel_has_a_section_for_each_need() {
    let shown = panel(&room(""), Show::You);
    let headings: Vec<&str> = shown.sections.iter().map(|s| s.heading.as_str()).collect();
    assert_eq!(
        headings,
        ["Breath 100%", "Warmth 100%", "Energy 100%", "Nerve 100%"]
    );
    assert!(shown.sections.iter().all(|s| s.note.is_some()));
    assert_eq!(shown.note.as_deref(), Some("Nothing slows you yet."));
}

#[test]
fn panels_have_a_plain_json_name() {
    let read = |text: &str| serde_json::from_str::<Show>(text).unwrap();
    assert_eq!(read(r#""inventory""#), Show::Inventory);
    assert_eq!(read(r#"{ "around": { "into": null } }"#), AROUND);
    // A choice's `opens` goes back just as it came.
    let shown = Show::Where {
        construction: 1,
        picks: [None; PICK_ROWS],
    };
    let text = serde_json::to_string(&shown).unwrap();
    assert_eq!(read(&text), shown);
}

/// A number that's sometimes sensible and sometimes far out of range.
fn wild(rng: &mut GameRng) -> usize {
    match rng.below(6) {
        0 => usize::MAX,
        1 => 70_000,
        _ => rng.below(5) as usize,
    }
}

fn wild_show(rng: &mut GameRng) -> Show {
    let small = u16::try_from(wild(rng)).unwrap_or(u16::MAX);
    let odd = Some(ItemRef {
        kind: small,
        material: small,
    });
    let path = ItemPath {
        worn: wild(rng),
        pocket: wild(rng),
        index: wild(rng),
    };
    let making = match rng.below(2) {
        0 => crate::making::Making::Craft(small),
        _ => crate::making::Making::Build(small),
    };
    let picks = [odd, None, odd, None];
    let row = wild(rng);
    let question = Question { making, row, picks };
    let all = [
        Show::Move(path),
        Show::From(question),
        Show::Where {
            construction: small,
            picks,
        },
        Show::Around {
            into: Some(Place::Pocket {
                worn: wild(rng),
                pocket: wild(rng),
            }),
        },
    ];
    all[rng.below(4) as usize]
}

/// The server is asked for panels from the network, so whatever numbers
/// they hold, the worst that may happen is a panel with nothing on it.
#[test]
fn no_panel_however_wild_can_stop_the_game() {
    let world = holding(SCRAP);
    let mut rng = GameRng::new(7, Stream::Ambient);
    for _ in 0..2000 {
        let _ = panel(&world, wild_show(&mut rng));
    }
}
