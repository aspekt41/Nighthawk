//! Loading what the terminal shows: the shared content and maps
//! (`nighthawk_api::content`), plus this front-end's own tile set and
//! action keys.

use std::path::{Path, PathBuf};

use nighthawk_sim::{Content, LoadedMap};

pub use nighthawk_api::content::*;

use crate::skin::Skin;

/// Loads this front-end's tile set and action keys from `data_dir`'s
/// `tui/` folder, and checks they fit `content`. The sim never sees them.
pub fn load_skin(data_dir: &Path, content: &Content) -> Result<Skin, LoadError> {
    let dir = data_dir.join("tui");
    let tiles = read(&dir.join(Skin::TILES_FILE))?;
    let keys = read(&dir.join(Skin::KEYS_FILE))?;
    Skin::parse(&tiles, &keys, content).map_err(|e| LoadError::Skin(e.to_string()))
}

/// The map file `target` names (from `--edit`, or the ship new games
/// start on, for the editor): a path, or a ship's name in the data
/// folder's `maps/` (`./data` if no data folder is found, which the
/// error on opening it will then name).
pub fn ship_file(target: &str) -> PathBuf {
    let candidates = data_dir_candidates();
    let dir = find_data_dir(&candidates).unwrap_or(Path::new("data"));
    crate::editor::ship_path(dir, target)
}

/// Finds the data folder and loads the map new games start on: `ship`
/// (a file name in `data/maps/` without `.json`), or [`START_MAP`]; and
/// the tile set and keys to show it with.
pub fn load_start(ship: Option<&str>) -> Result<(LoadedMap, Skin), LoadError> {
    let dir = data_dir()?;
    let map = load_map(&dir, ship.unwrap_or(START_MAP))?;
    let skin = load_skin(&dir, &map.content)?;
    Ok((map, skin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nighthawk_sim::parse_map;
    use std::fs;

    fn repo_data_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    /// A temporary data folder with copies of the real content folders,
    /// and the tile set and keys, in it (not `tui/schema/`, a folder).
    fn data_dir_with_content() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for folder in nighthawk_sim::CONTENT_FOLDERS.into_iter().chain(["tui"]) {
            fs::create_dir(dir.path().join(folder)).unwrap();
            let entries = fs::read_dir(repo_data_dir().join(folder)).unwrap();
            let files = entries.map(|e| e.unwrap().path()).filter(|p| p.is_file());
            for from in files {
                fs::copy(
                    &from,
                    dir.path().join(folder).join(from.file_name().unwrap()),
                )
                .unwrap();
            }
        }
        dir
    }

    #[test]
    fn ship_files_are_found_in_the_data_folder_or_given_as_paths() {
        let start = ship_file(START_MAP);
        assert!(start.ends_with("maps/nighthawk.json"), "{start:?}");
        assert!(start.is_file());
        assert_eq!(ship_file("/tmp/copy.json"), PathBuf::from("/tmp/copy.json"));
    }

    #[test]
    fn a_worn_data_defined_lamp_can_be_switched_unloaded_and_reloaded() {
        use crate::app::{App, Screen};
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let dir = data_dir_with_content();
        let headlamp = r#"{ "items": [{ "id":"headlamp","name":"headlamp","description":"Test lamp",
            "material":"steel","volume_ml":100,"solid_percent":50,"light":2,
            "wear":{"slot":"head","pockets":[]},"power":{"watts":10,"cell":"power_cell"} }] }"#;
        fs::write(dir.path().join("items/headlamp.json"), headlamp).unwrap();
        let content = load_content(dir.path()).unwrap();
        let map = parse_map(
            r#"{ "id":"lamp","name":"Lamp",
            "player_wears":[{"item":"headlamp","charge_percent":100},{"item":"jumpsuit"}],
            "legend":{"@":"deck_plating"},"decks":[{"rows":["@"]}] }"#,
            &content,
        )
        .unwrap();
        let mut app = App::new(
            map,
            crate::skin::Skin::shipped().clone(),
            None,
            Some(1),
            || 1,
        );
        for c in "iaura".chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        let Screen::Playing(world) = &app.screen else {
            panic!("game closed")
        };
        let lamp = &world.worn()[0];
        assert!(lamp.on);
        assert_eq!(world.charge(lamp), Some((299_980, 300_000)));
    }

    /// What loading the tile set and keys in `dir` says, after `change`
    /// is made to the text of `file` in its `tui/` folder.
    fn skin_error(file: &str, change: impl Fn(String) -> String) -> String {
        let dir = data_dir_with_content();
        let path = dir.path().join("tui").join(file);
        fs::write(&path, change(fs::read_to_string(&path).unwrap())).unwrap();
        let content = load_content(dir.path()).unwrap();
        let err = load_skin(dir.path(), &content).unwrap_err();
        assert!(matches!(err, LoadError::Skin(_)));
        err.to_string()
    }

    #[test]
    fn an_action_key_that_clashes_with_a_game_key_stops_loading() {
        let clash = skin_error("keys.json", |t| t.replace(r#""cut": "x""#, r#""cut": "h""#));
        assert_eq!(
            clash,
            r#"data/tui/keys.json: action "cut" uses the key 'h', which is a movement key"#
        );
    }

    #[test]
    fn mistakes_in_the_action_keys_name_the_file_and_the_action() {
        // Plain strings, not raw ones, where there's an apostrophe: the
        // complexity checker misreads one inside a raw string.
        let cases: [(&str, &str, &str); 5] = [
            (
                "\"cut\": \"x\"",
                "\"cut\": \"w\"",
                "actions \"cut\" and \"weld\" both use the key 'w'",
            ),
            (
                "\"cut\": \"x\"",
                "\"cut\": \"xx\"",
                "action \"cut\"'s key is \"xx\", which isn't one character",
            ),
            (r#""cut": "x","#, "", r#"action "cut" has no key"#),
            (
                "\"cut\": \"x\"",
                "\"cut\": \"x\", \"dance\": \"z\"",
                "actions lists \"dance\", but there's no such action",
            ),
            (r#""actions""#, r#""verbs""#, "unknown field `verbs`"),
        ];
        for (old, new, message) in cases {
            let error = skin_error("keys.json", |t| t.replace(old, new));
            assert!(error.starts_with("data/tui/keys.json: "), "{error}");
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn mistakes_in_the_tile_set_name_the_file_and_the_thing() {
        let cases: [(&str, &str, &str); 8] = [
            (
                r#""door": { "glyph": "+", "colour": "light_red" },"#,
                "",
                r#"structure "door" has no tile"#,
            ),
            (r#""scrap": "*","#, "", r#"item "scrap" has no tile"#),
            (
                r#""steel": "grey","#,
                "",
                r#"material "steel" has no colour"#,
            ),
            (
                "\"cable\": \"=\"",
                "\"cable\": \"=\", \"rope\": \"~\"",
                "cables lists \"rope\", but there's no such cable",
            ),
            (
                r#""glyph": "·""#,
                r#""glyph": "··""#,
                "structure \"floor_grating\"'s glyph is \"··\"",
            ),
            (
                "\"scrap\": \"*\"",
                "\"scrap\": \"\"",
                "item \"scrap\"'s glyph is \"\"",
            ),
            (
                r#""steel": "grey""#,
                r#""steel": "plaid""#,
                "unknown variant `plaid`",
            ),
            (
                r#""cable": "=""#,
                r#""cable": "=", "cable": "%""#,
                r#""cable" is listed twice"#,
            ),
        ];
        for (old, new, message) in cases {
            let error = skin_error("tiles.json", |t| t.replace(old, new));
            assert!(error.starts_with("data/tui/tiles.json: "), "{error}");
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn a_missing_tile_set_is_a_read_error_naming_it() {
        let dir = data_dir_with_content();
        fs::remove_file(dir.path().join("tui/tiles.json")).unwrap();
        let content = load_content(dir.path()).unwrap();
        let err = load_skin(dir.path(), &content).unwrap_err();
        assert!(matches!(err, LoadError::Read { .. }));
        assert!(err.to_string().contains("tiles.json"), "{err}");
    }
}
