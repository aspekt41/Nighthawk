//! Finding the `data/` folder and loading content files from it.
//!
//! The sim never touches files (decision D18), so reading from disk happens
//! here in the front-end. The sim only ever sees the files' text.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nighthawk_sim::{Content, ContentError, ContentFile, LoadedMap, MapError, parse_map};

use crate::skin::{Skin, SkinError};

/// The map a new game starts on unless `--ship` names another, as a file
/// name in `data/maps/` (no `.json`): the Nighthawk, the big ship (D95).
pub const START_MAP: &str = "nighthawk";

/// Environment variable that points at a data folder somewhere else.
const DATA_ENV: &str = "NIGHTHAWK_DATA";

/// Anything that can stop the game from loading its content.
#[derive(Debug)]
pub enum LoadError {
    NoDataDir {
        tried: Vec<PathBuf>,
    },
    Read {
        path: PathBuf,
        source: io::Error,
    },
    Map {
        path: PathBuf,
        source: MapError,
    },
    /// A mistake in one of the content folders, like `data/materials/`
    /// (the error names the folder and the file).
    Content(ContentError),
    /// A mistake in the tile set or the action keys in `data/tui/`, like
    /// a structure with no tile or an action key that clashes with one of
    /// the game's own keys (the error names the file).
    Skin(SkinError),
}

/// Lets `?` turn a content mistake into a `LoadError`, which is what
/// `Content::load` needs to hand its errors back in our error type.
impl From<ContentError> for LoadError {
    fn from(error: ContentError) -> Self {
        LoadError::Content(error)
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::NoDataDir { tried } => {
                write!(f, "could not find the data folder; looked in:")?;
                for path in tried {
                    write!(f, "\n  {}", path.display())?;
                }
                write!(f, "\nSet {DATA_ENV} to the folder that holds maps/.")
            }
            LoadError::Read { path, source } => {
                write!(f, "could not read {}: {source}", path.display())
            }
            LoadError::Map { path, source } => write!(f, "{}: {source}", path.display()),
            LoadError::Content(source) => write!(f, "data/{}: {source}", source.folder()),
            LoadError::Skin(source) => write!(f, "{source}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Where to look for the data folder, most specific first:
/// 1. `$NIGHTHAWK_DATA`, if set
/// 2. `./data`, for running from the repository root
/// 3. the repository's `data/` as it was at build time, so `cargo run` works
///    from any directory during development
pub fn data_dir_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::var_os(DATA_ENV) {
        candidates.push(PathBuf::from(dir));
    }
    candidates.push(PathBuf::from("data"));
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    candidates
}

/// The first candidate that is an existing directory.
pub fn find_data_dir(candidates: &[PathBuf]) -> Option<&Path> {
    candidates.iter().map(PathBuf::as_path).find(|p| p.is_dir())
}

/// Reads a file's text, with an error that names the file.
fn read(path: &Path) -> Result<String, LoadError> {
    fs::read_to_string(path).map_err(|source| LoadError::Read {
        path: path.to_path_buf(),
        source,
    })
}

/// Every `.json` file in the folder `dir`, sorted by name so the content
/// always loads in the same order.
fn read_folder(dir: &Path) -> Result<Vec<ContentFile>, LoadError> {
    let entries = fs::read_dir(dir).map_err(|source| LoadError::Read {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|p| {
            let name = p
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            Ok(ContentFile::new(name, read(p)?))
        })
        .collect()
}

/// Loads and checks every content folder in `data_dir` (`materials/`,
/// `structures/` and so on). The sim decides which folders there are; this
/// only says how to read one.
pub fn load_content(data_dir: &Path) -> Result<Content, LoadError> {
    Content::load(|folder| read_folder(&data_dir.join(folder)))
}

/// Loads this front-end's tile set and action keys from `data_dir`'s
/// `tui/` folder, and checks they fit `content`. The sim never sees them.
pub fn load_skin(data_dir: &Path, content: &Content) -> Result<Skin, LoadError> {
    let dir = data_dir.join("tui");
    let tiles = read(&dir.join(Skin::TILES_FILE))?;
    let keys = read(&dir.join(Skin::KEYS_FILE))?;
    Skin::parse(&tiles, &keys, content).map_err(LoadError::Skin)
}

/// Loads and checks `data/maps/<map_id>.json`, along with the structures
/// and materials its tiles are.
pub fn load_map(data_dir: &Path, map_id: &str) -> Result<LoadedMap, LoadError> {
    let content = load_content(data_dir)?;
    let path = data_dir.join("maps").join(format!("{map_id}.json"));
    let text = read(&path)?;
    parse_map(&text, &content).map_err(|source| LoadError::Map { path, source })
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
    let candidates = data_dir_candidates();
    let dir = find_data_dir(&candidates).ok_or_else(|| LoadError::NoDataDir {
        tried: candidates.clone(),
    })?;
    let map = load_map(dir, ship.unwrap_or(START_MAP))?;
    let skin = load_skin(dir, &map.content)?;
    Ok((map, skin))
}

/// Just the map new games start on, for tests.
#[cfg(test)]
pub fn load_start_map(ship: Option<&str>) -> Result<LoadedMap, LoadError> {
    load_start(ship).map(|(map, _)| map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_data_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    #[test]
    fn first_existing_directory_wins() {
        let real = repo_data_dir();
        let candidates = vec![
            PathBuf::from("/definitely/not/here"),
            real.clone(),
            std::env::temp_dir(),
        ];
        assert_eq!(find_data_dir(&candidates), Some(real.as_path()));
    }

    #[test]
    fn no_existing_directory_gives_none() {
        let candidates = vec![PathBuf::from("/definitely/not/here")];
        assert_eq!(find_data_dir(&candidates), None);
    }

    #[test]
    fn files_are_not_data_directories() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert_eq!(find_data_dir(&[file]), None);
    }

    #[test]
    fn candidates_end_with_local_then_build_time_data_dirs() {
        let candidates = data_dir_candidates();
        let n = candidates.len();
        assert!(n >= 2);
        assert_eq!(candidates[n - 2], PathBuf::from("data"));
        assert_eq!(candidates[n - 1], repo_data_dir());
    }

    #[test]
    fn ship_files_are_found_in_the_data_folder_or_given_as_paths() {
        let start = ship_file(START_MAP);
        assert!(start.ends_with("maps/nighthawk.json"), "{start:?}");
        assert!(start.is_file());
        assert_eq!(ship_file("/tmp/copy.json"), PathBuf::from("/tmp/copy.json"));
    }

    #[test]
    fn the_start_world_loads_from_the_default_locations() {
        let map = load_start_map(None).unwrap();
        assert_eq!(map.name, "The Nighthawk");
        assert_eq!(map.deck_names[0], "Stasis and medical deck");
    }

    #[test]
    fn loads_the_real_starting_map() {
        let world = nighthawk_sim::World::new(load_map(&repo_data_dir(), START_MAP).unwrap(), 1);
        assert_eq!(world.area_name(), "Stasis and medical deck");
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn missing_map_file_is_a_read_error() {
        let err = load_map(&repo_data_dir(), "no_such_map").unwrap_err();
        assert!(matches!(err, LoadError::Read { .. }));
        assert!(err.to_string().contains("no_such_map.json"));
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

    #[test]
    fn broken_map_file_names_the_file_in_the_error() {
        let dir = data_dir_with_content();
        fs::create_dir(dir.path().join("maps")).unwrap();
        fs::write(dir.path().join("maps/bad.json"), r#"{ "id": "bad" }"#).unwrap();

        let err = load_map(dir.path(), "bad").unwrap_err();

        assert!(matches!(err, LoadError::Map { .. }));
        assert!(err.to_string().contains("bad.json"));
    }

    #[test]
    fn a_missing_content_folder_is_a_read_error_naming_it() {
        let dir = tempfile::tempdir().unwrap();
        let missing = load_map(dir.path(), "aft_ring").unwrap_err();
        assert!(matches!(missing, LoadError::Read { .. }));
        let first = nighthawk_sim::CONTENT_FOLDERS[0];
        assert!(missing.to_string().contains(first), "{missing}");
    }

    #[test]
    fn broken_content_names_the_folder_and_the_file() {
        // Every content folder the sim asks for, one at a time.
        for folder in nighthawk_sim::CONTENT_FOLDERS {
            let dir = data_dir_with_content();
            fs::write(dir.path().join(folder).join("zz_broken.json"), "{}").unwrap();
            let err = load_map(dir.path(), "aft_ring").unwrap_err();
            assert!(matches!(err, LoadError::Content(_)), "{folder}: {err}");
            let message = err.to_string();
            assert!(
                message.starts_with(&format!(
                    "data/{folder}: invalid {folder} file zz_broken.json"
                )),
                "{message}"
            );
        }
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

    #[test]
    fn only_json_files_are_content() {
        let dir = data_dir_with_content();
        fs::write(dir.path().join("materials/notes.txt"), "not json").unwrap();
        assert!(load_content(dir.path()).is_ok());
    }

    #[test]
    fn the_real_content_loads() {
        let content = load_content(&repo_data_dir()).unwrap();
        assert!(content.material_index("nanocarbon_alloy").is_some());
        assert!(content.structure_index("hull_plating").is_some());
        assert!(content.item_type_index("basic_laser_cutter").is_some());
    }

    #[test]
    fn missing_data_dir_lists_where_it_looked() {
        let err = LoadError::NoDataDir {
            tried: vec![PathBuf::from("/a"), PathBuf::from("/b")],
        };
        let msg = err.to_string();
        assert!(msg.contains("/a") && msg.contains("/b") && msg.contains(DATA_ENV));
    }
}
