//! The `nighthawk-ship` command, run on the shipped maps and on saves.

use std::fs;
use std::path::{Path, PathBuf};

use nighthawk_ship::cli::{MARK, run};
use nighthawk_ship::files;

fn map(name: &str) -> String {
    files::default_data_dir()
        .join(format!("maps/{name}.json"))
        .display()
        .to_string()
}

/// What running the command prints, or its error.
fn ship(args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let mut out = Vec::new();
    match run(&args, &mut out) {
        Ok(()) => Ok(String::from_utf8(out).unwrap()),
        Err(e) => Err(e.to_string()),
    }
}

fn ok(args: &[&str]) -> String {
    ship(args).unwrap_or_else(|e| panic!("{args:?}: {e}"))
}

fn err(args: &[&str]) -> String {
    ship(args).expect_err("should fail")
}

#[test]
fn help_and_mistakes_show_how_to_use_it() {
    assert!(ok(&["help"]).contains("commands:"));
    assert!(err(&["frobnicate"]).contains("I don't understand that."));
    assert!(err(&["--data"]).contains("--data needs a folder"));
}

#[test]
fn find_says_where_every_matching_item_is() {
    let found = ok(&["find", &map("nighthawk"), "laser_cutter"]);
    assert!(found.contains("basic_laser_cutter"), "{found}");
    assert!(found.contains("industrial_laser_cutter"), "{found}");
    assert!(found.ends_with("(2 rows)\n"), "{found}");
}

#[test]
fn holding_lists_the_furniture_with_a_matching_item_inside() {
    let held = ok(&["holding", &map("aft_ring"), "cutter"]);
    assert!(
        held.contains("locker") && held.contains("basic_laser_cutter"),
        "{held}"
    );
    assert!(held.ends_with("(1 rows)\n"), "{held}");
}

#[test]
fn sql_runs_any_query_and_prints_nulls_as_blanks() {
    let rows = ok(&[
        "sql",
        &map("aft_ring"),
        "SELECT 1 AS one, NULL AS none, 2.5 AS half, x'41' AS blob",
    ]);
    assert_eq!(
        rows,
        "one  none  half  blob\n1          2.5   A\n(1 rows)\n"
    );
    assert!(
        err(&["sql", &map("aft_ring"), "SELECT nonsense FROM nowhere"]).contains("no such table")
    );
}

#[test]
fn tables_lists_the_tables_and_views() {
    let tables = ok(&["tables", &map("aft_ring")]);
    for name in [
        "tiles",
        "items",
        "furniture",
        "item_places",
        "rooms",
        "glyphs",
    ] {
        assert!(tables.contains(name), "{name}");
    }
}

#[test]
fn draw_draws_a_deck_and_marks_what_a_query_finds() {
    let file = map("aft_ring");
    let plain = ok(&["draw", &file, "0"]);
    assert!(
        plain.contains("@") && plain.ends_with("(0 tiles marked)\n"),
        "{plain}"
    );
    let scrap = "SELECT x, y, z FROM item_places WHERE kind = 'scrap'";
    let marked = ok(&["draw", &file, "0", scrap]);
    assert!(marked.contains(MARK), "{marked}");
    // Without a z column, the same tiles are marked on every deck.
    let anywhere = ok(&["draw", &file, "1", "SELECT 1 AS x, 1 AS y"]);
    assert!(anywhere.ends_with("(1 tiles marked)\n"), "{anywhere}");
    assert!(err(&["draw", &file, "deck"]).contains("isn't a deck number"));
    assert!(err(&["draw", &file, "0", "SELECT 1 AS a"]).contains("columns named x and y"));
}

#[test]
fn rooms_add_up_each_air_space() {
    let rooms = ok(&[
        "sql",
        &map("aft_ring"),
        "SELECT count(*) AS n FROM rooms WHERE kpa > 100",
    ]);
    assert!(
        !rooms.contains("\n0\n"),
        "the stasis bay is at full pressure: {rooms}"
    );
}

#[test]
fn export_writes_a_database_that_opens_again() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("ship.db").display().to_string();
    assert!(ok(&["export", &map("aft_ring"), &db]).starts_with("wrote"));
    assert!(err(&["export", &map("aft_ring"), &db]).contains("already exists"));
    let found = ok(&["find", &db, "scrap"]);
    assert!(found.contains("polyester"), "{found}");
    let missing = dir.path().join("missing.db").display().to_string();
    assert!(err(&["find", &missing, "scrap"]).contains("no such ship database"));
}

#[test]
fn data_picks_the_content_folder() {
    let dir = tempfile::tempdir().unwrap();
    let data = files::default_data_dir().display().to_string();
    assert!(ok(&["--data", &data, "find", &map("aft_ring"), "boots"]).contains("work_boots"));
    let empty = dir.path().display().to_string();
    assert!(err(&["--data", &empty, "find", &map("aft_ring"), "boots"]).contains(&empty));
}

#[test]
fn a_missing_file_is_named_in_the_error() {
    assert!(err(&["find", "/no/such/map.json", "x"]).contains("/no/such/map.json"));
}

#[test]
fn rewrite_prints_the_same_map() {
    let text = ok(&["rewrite", &map("aft_ring")]);
    let content = files::content(&files::default_data_dir()).unwrap();
    let original = fs::read_to_string(map("aft_ring")).unwrap();
    let a = nighthawk_sim::parse_map(&text, &content).unwrap();
    let b = nighthawk_sim::parse_map(&original, &content).unwrap();
    assert_eq!(a, b);
}

/// A save of a new game on the starting ship, with scrap in a pocket, as
/// a file in `dir`.
fn save_with_pocketed_scrap(dir: &Path) -> PathBuf {
    let content = files::content(&files::default_data_dir()).unwrap();
    let loaded = nighthawk_sim::parse_map(&fs::read_to_string(map("aft_ring")).unwrap(), &content);
    let world = nighthawk_sim::World::new(loaded.unwrap(), 1);
    let mut save: serde_json::Value =
        serde_json::from_str(&nighthawk_sim::save_to_string(&world)).unwrap();
    let scrap = save["world"]["floor_items"][0]["item"].clone();
    save["world"]["worn"][0]["pockets"][0] = serde_json::json!([scrap]);
    let path = dir.join("save.json");
    fs::write(&path, save.to_string()).unwrap();
    path
}

#[test]
fn a_save_opens_with_its_air_in_the_tiles_and_items_in_pockets() {
    let dir = tempfile::tempdir().unwrap();
    let save = save_with_pocketed_scrap(dir.path()).display().to_string();
    let source = ok(&[
        "sql",
        &save,
        "SELECT source, pressure_percent FROM ship, decks LIMIT 1",
    ]);
    assert!(source.contains("save"), "{source}");
    let pocket = ok(&[
        "sql",
        &save,
        "SELECT kind, pocket, place FROM items JOIN item_places USING (id, kind) WHERE pocket IS NOT NULL",
    ]);
    assert!(pocket.contains("scrap  0       worn"), "{pocket}");
    assert!(
        err(&["rewrite", &save]).contains("map"),
        "a save isn't a map"
    );
}

#[test]
fn a_cell_in_a_tool_sits_in_its_slot() {
    let slot = ok(&[
        "sql",
        &map("aft_ring"),
        "SELECT c.kind FROM items c JOIN items t ON t.id = c.parent WHERE c.pocket IS NULL AND t.kind = 'basic_laser_cutter'",
    ]);
    assert!(slot.contains("power_cell"), "{slot}");
    let place = ok(&[
        "sql",
        &map("aft_ring"),
        "SELECT place FROM item_places WHERE inside_item IS NOT NULL",
    ]);
    assert!(place.contains("furniture"), "{place}");
}

#[test]
fn only_a_save_says_it_is_one() {
    assert!(!files::is_save("not json"));
    assert!(!files::is_save("{}"));
}

#[test]
fn draw_takes_its_glyphs_from_the_tile_set_and_without_one_draws_question_marks() {
    let file = map("aft_ring");
    let query = "SELECT glyph FROM kind_glyphs WHERE kind = 'structure' AND id = 'bulkhead'";
    assert_eq!(ok(&["sql", &file, query]), "glyph\n#\n(1 rows)\n");
    // The same content in a folder of its own, with no tui/tiles.json.
    let dir = tempfile::tempdir().unwrap();
    for folder in nighthawk_sim::CONTENT_FOLDERS {
        let to = dir.path().join(folder);
        fs::create_dir(&to).unwrap();
        for entry in fs::read_dir(files::default_data_dir().join(folder)).unwrap() {
            let from = entry.unwrap().path();
            fs::copy(&from, to.join(from.file_name().unwrap())).unwrap();
        }
    }
    let data = dir.path().display().to_string();
    let drawn = ok(&["--data", &data, "draw", &file, "0"]);
    let first = drawn.lines().next().unwrap();
    assert!(first.chars().all(|c| c == '?'), "{first}");
    assert!(drawn.contains('@'), "the player needs no tile set");
}
