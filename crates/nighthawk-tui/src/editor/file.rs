//! Reading a map file into the editor and writing it back: the only file
//! I/O the editor does, kept here so the rest is plain logic.
//!
//! Saving is careful: the map is written with the sim's `write_map`,
//! then the text is loaded again with `parse_map` and must give back
//! exactly the map being edited. Only then is the file touched, so a
//! save can never leave a map file that loads as something else.

use std::fs;
use std::path::{Path, PathBuf};

use nighthawk_sim::{Content, LoadedMap, WriteError, parse_map, write_map};

/// Where `target` (from `--edit`) is: a path if it looks like one (it
/// has a `/` or ends in `.json`), else the name of a ship in
/// `data_dir/maps/`, like `aft_ring`.
pub fn ship_path(data_dir: &Path, target: &str) -> PathBuf {
    if target.contains('/') || target.ends_with(".json") {
        return PathBuf::from(target);
    }
    data_dir.join("maps").join(format!("{target}.json"))
}

/// The text of the map file at `path`, and the map it loads as, made of
/// `content`.
pub fn open(path: &Path, content: &Content) -> Result<(String, LoadedMap), String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let map = parse_map(&text, content).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((text, map))
}

/// The text to save `map` as, written by `write` (the sim's `write_map`
/// in the game; tests pass a broken writer) given the file's old text
/// `like`, once it's checked to load back as exactly `map`.
pub fn checked_text(
    map: &LoadedMap,
    like: &str,
    write: impl Fn(&LoadedMap, Option<&str>) -> Result<String, WriteError>,
) -> Result<String, String> {
    let text = write(map, Some(like)).map_err(|e| format!("Not saved: {e}."))?;
    let back = parse_map(&text, &map.content)
        .map_err(|e| format!("Not saved: the written map wouldn't load: {e}"))?;
    if back != *map {
        return Err("Not saved: the written map would load as a different map.".into());
    }
    Ok(text)
}

/// Saves `map` to `path` as [`checked_text`] writes it, with the sim's
/// writer. Returns the text saved, which becomes the next save's `like`.
pub fn save(map: &LoadedMap, like: &str, path: &Path) -> Result<String, String> {
    let text = checked_text(map, like, write_map)?;
    fs::write(path, &text).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load_start_map;

    /// The shipped starting ship's file.
    fn start_file() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/maps/aft_ring.json")
    }

    #[test]
    fn names_are_ships_and_anything_like_a_path_is_a_path() {
        let data = Path::new("/data");
        assert_eq!(ship_path(data, "aft_ring"), data.join("maps/aft_ring.json"));
        assert_eq!(ship_path(data, "copy.json"), PathBuf::from("copy.json"));
        assert_eq!(ship_path(data, "/tmp/x"), PathBuf::from("/tmp/x"));
    }

    #[test]
    fn opening_a_missing_or_broken_file_says_which() {
        let content = load_start_map(None).unwrap().content;
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("none.json");
        let err = open(&missing, &content).unwrap_err();
        assert!(
            err.contains("could not read") && err.contains("none.json"),
            "{err}"
        );
        let broken = dir.path().join("broken.json");
        fs::write(&broken, "{ not a map").unwrap();
        let err = open(&broken, &content).unwrap_err();
        assert!(err.starts_with(&broken.display().to_string()), "{err}");
    }

    #[test]
    fn an_unchanged_map_saves_as_the_text_it_came_from() {
        let content = load_start_map(None).unwrap().content;
        let (text, map) = open(&start_file(), &content).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copy.json");
        let saved = save(&map, &text, &path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        assert_eq!(open(&path, &content).unwrap().1, map);
    }

    #[test]
    fn a_save_that_cant_be_written_or_checked_leaves_the_file_alone() {
        let content = load_start_map(None).unwrap().content;
        let (text, map) = open(&start_file(), &content).unwrap();
        let dir = tempfile::tempdir().unwrap();
        // No such folder: the write fails, and says where.
        let nowhere = dir.path().join("no/such/folder.json");
        let err = save(&map, &text, &nowhere).unwrap_err();
        assert!(err.starts_with("Could not save"), "{err}");
        // A writer that's wrong is caught before anything is written.
        let broken = |_: &LoadedMap, _: Option<&str>| Ok("{}".to_string());
        let err = checked_text(&map, &text, broken).unwrap_err();
        assert!(err.contains("wouldn't load"), "{err}");
        let mut other = map.clone();
        other.name = "Another ship".into();
        let wrong = |_: &LoadedMap, like: Option<&str>| write_map(&other, like);
        let err = checked_text(&map, &text, wrong).unwrap_err();
        assert!(err.contains("different map"), "{err}");
        let refused =
            |_: &LoadedMap, _: Option<&str>| Err(WriteError::Undrawable("a test says no".into()));
        let err = checked_text(&map, &text, refused).unwrap_err();
        assert!(err.contains("a test says no"), "{err}");
    }
}
