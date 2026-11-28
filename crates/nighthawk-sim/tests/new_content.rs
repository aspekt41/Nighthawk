//! The proof that content is all data (decision D43): a whole new mechanic,
//! riveting, added without a line of Rust that knows about it.
//!
//! The shipped `data/` is loaded with one extra file per folder: a `RIVET`
//! quality, a rivet gun with `RIVET 1`, a Rivet action, and a recipe
//! that rivets a hull crack shut with one scrap. Then a tiny map is played:
//! the crack can't be riveted until the rivet gun is picked up, and then it can.
//! The last test checks that no Rust outside tests mentions riveting.

mod common;

use std::fs;

use nighthawk_sim::{
    Blocked, Command, Content, ContentError, ContentFile, Dir, Event, Pos, Vertical, World,
    options_at, parse_map,
};

/// The extra content, per folder: what a modder would write.
fn riveting(folder: &str) -> Option<&'static str> {
    Some(match folder {
        "qualities" => {
            r#"{ "qualities": [ { "id": "RIVET", "name": "riveting",
                 "description": "Joining plates with rivets." } ] }"#
        }
        "items" => {
            r#"{ "items": [ { "id": "rivet_gun", "name": "rivet gun",
                 "description": "A pneumatic rivet gun.", "glyph": "!", "material": "steel",
                 "volume_ml": 300, "solid_percent": 50, "qualities": { "RIVET": 1 } } ] }"#
        }
        "actions" => {
            r#"{ "actions": [ { "id": "rivet", "name": "Rivet", "key": "z", "reach": 1,
                 "clear_of_items": true, "done": "You rivet the {was} shut." } ] }"#
        }
        "recipes" => {
            r#"{ "recipes": [ { "id": "rivet_hull_crack", "action": "rivet",
                 "from": "hull_crack", "to": "hull_plating", "seconds": 90,
                 "needs": { "RIVET": 1 }, "uses": [ { "item": "scrap", "count": 1 } ],
                 "material": "from_used" } ] }"#
        }
        _ => return None,
    })
}

/// The shipped content, plus the riveting files.
fn content_with_riveting() -> Content {
    Content::load(|folder| {
        let mut files = common::read_folder(folder);
        files.extend(riveting(folder).map(|text| ContentFile::new("zz_riveting.json", text)));
        Ok::<_, ContentError>(files)
    })
    .unwrap_or_else(|e| panic!("data/{}: {e}", e.folder()))
}

/// A one-room ship made of shipped structures: a hull crack `x` north of
/// the player, and a rivet gun and a scrap lying just east.
///
/// ```text
/// HHxHH
/// H.@tH
/// HHHHH
/// ```
fn riveting_world() -> World {
    let rows = ["HHxHH", "H.@tH", "HHHHH"];
    let json = format!(
        r#"{{ "id": "workshop", "name": "Workshop", "player_wears": [ {{ "item": "jumpsuit" }} ],
             "legend": {{ "H": "hull_plating", ".": "deck_plating", "@": "deck_plating",
                         "x": "hull_crack",
                         "t": {{ "structure": "deck_plating",
                                 "items": [ {{ "item": "rivet_gun" }}, {{ "item": "scrap" }} ] }} }},
             "decks": [ {{ "name": "Workshop", "rows": {rows:?} }} ] }}"#
    );
    World::new(parse_map(&json, &content_with_riveting()).unwrap(), 1)
}

const CRACK: Pos = Pos::new(2, 0, 0);
const PILE: Pos = Pos::new(3, 1, 0);

fn action(world: &World, id: &str) -> u16 {
    world
        .content()
        .action_index(id)
        .unwrap_or_else(|| panic!("no action {id:?}"))
}

#[test]
fn the_crack_offers_riveting_but_needs_the_rivet_gun() {
    let world = riveting_world();
    let rivet = action(&world, "rivet");
    let option = options_at(&world, CRACK)
        .into_iter()
        .find(|o| o.action == rivet)
        .expect("the menu offers Rivet on the crack");
    let quality = world.content().quality_index("RIVET").unwrap();
    assert_eq!(option.blocked, Some(Blocked::Needs { quality, level: 1 }));
}

#[test]
fn with_the_rivet_gun_and_a_scrap_the_crack_is_riveted_shut() {
    let mut world = riveting_world();
    world.apply(Command::Interact {
        at: PILE,
        action: action(&world, "pick_up"),
    });
    let rivet = action(&world, "rivet");
    let before = world.seconds();
    let events = world.apply(Command::Interact {
        at: CRACK,
        action: rivet,
    });

    let crack = world.content().structure_index("hull_crack").unwrap();
    let riveted = Event::Transformed {
        at: CRACK,
        action: rivet,
        was: crack,
    };
    assert_eq!(events.last(), Some(&riveted));
    assert_eq!(world.seconds() - before, 90);
    assert_eq!(world.structure_at(CRACK).unwrap().id, "hull_plating");
    assert_eq!(
        world.material_at(CRACK).unwrap().id,
        "steel",
        "from the scrap"
    );
    assert_eq!(
        world.map().get(CRACK).unwrap().hole_cm2(),
        0,
        "no more leak"
    );
    let scrap = world.item_type_index("scrap").unwrap();
    assert_eq!(world.carried_count(scrap), 0, "the scrap was used");
    let line = world
        .content()
        .action("rivet")
        .unwrap()
        .done_text("cracked hull", "");
    assert_eq!(line, "You rivet the cracked hull shut.");
}

#[test]
fn the_shipped_ship_still_loads_with_riveting_added() {
    let text = fs::read_to_string(common::data_dir().join("maps/aft_ring.json")).unwrap();
    let mut world = World::new(parse_map(&text, &content_with_riveting()).unwrap(), 1);
    assert_eq!(world.area_name(), common::start_world(1).area_name());
    // Its real crack can be riveted now too, with no change to the map:
    // walk up to the crew deck and into the room with the crack in its
    // hull, so it's in sight.
    let route = [(Dir::SouthWest, 1), (Dir::North, 6), (Dir::East, 24)]
        .into_iter()
        .chain([(Dir::South, 3), (Dir::West, 11), (Dir::North, 3)])
        .chain([(Dir::NorthEast, 1), (Dir::North, 1)]);
    for (i, (dir, steps)) in route.enumerate() {
        if i == 3 {
            world.apply(Command::Climb(Vertical::Up));
        }
        for _ in 0..steps {
            world.apply(Command::Move(dir));
        }
    }
    assert_eq!(world.player(), Pos::new(23, 1, 1));
    let rivet = action(&world, "rivet");
    let real_crack = Pos::new(23, 0, 1);
    assert!(
        options_at(&world, real_crack)
            .iter()
            .any(|o| o.action == rivet)
    );
}

/// Every `.rs` file in `dir` and the folders inside it (a child module
/// like `world/build.rs` lives in one).
fn rust_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files
}

#[test]
fn no_rust_outside_tests_knows_about_riveting() {
    // Every source file, up to its test module, with comments left out
    // (a doc comment may use riveting as an example).
    let crates = common::data_dir().join("../crates");
    let mut checked = 0;
    for krate in ["nighthawk-sim", "nighthawk-tui"] {
        for path in rust_files(&crates.join(krate).join("src")) {
            let text = fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            let mentions: Vec<&str> = code
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .filter(|l| l.to_lowercase().contains("rivet"))
                .collect();
            assert!(mentions.is_empty(), "{}: {mentions:?}", path.display());
            checked += 1;
        }
    }
    assert!(checked > 20, "only {checked} files checked");
}
