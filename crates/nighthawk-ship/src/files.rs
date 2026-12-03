//! Reading ships from disk: the content in `data/`, a map or save file, or
//! a ship database. The sim never touches files, so this crate does it.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use nighthawk_sim::{
    Content, ContentFile, LoadedMap, SAVE_FORMAT, World, load_from_str, parse_map,
};
use rusqlite::Connection;

use crate::export::{self, KindGlyph};
use crate::ship::Ship;

/// Any error, boxed. `Box<dyn Error>` holds any type of error at all, which
/// suits a command-line tool that only ever prints them.
pub type Fallible<T> = Result<T, Box<dyn Error>>;

/// A ship read from a JSON file: a map as drawn, or a saved game. Both
/// are boxed (kept on the heap), so the enum itself stays small: an enum
/// is always as big as its biggest variant.
pub enum Loaded {
    Map(Box<LoadedMap>),
    Save(Box<World>),
}

impl Loaded {
    /// The ship, whichever kind it is.
    pub fn ship(&self) -> Ship<'_> {
        match self {
            Loaded::Map(map) => Ship::from_map(map),
            Loaded::Save(world) => Ship::from_world(world),
        }
    }
}

/// The repository's `data/` folder as it was when this was built, so the
/// tool works from anywhere during development.
pub fn default_data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// Every `.json` file in `dir`, sorted by name, as the sim wants them.
fn read_folder(dir: &Path) -> Fallible<Vec<ContentFile>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            Ok(ContentFile::new(name, read(p)?))
        })
        .collect()
}

/// A file's text, with an error that names the file.
pub fn read(path: &Path) -> Fallible<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()).into())
}

/// Loads and checks all the content in the data folder `data`.
pub fn content(data: &Path) -> Fallible<Content> {
    // `Content::load` wants a closure whose error can be made from a
    // `ContentError`; a boxed error can be made from any error.
    let loaded =
        Content::load(|folder| -> Result<_, Box<dyn Error>> { read_folder(&data.join(folder)) });
    loaded.map_err(|e| format!("{}: {e}", data.display()).into())
}

/// The sections of the tile set, and the kind of thing each is about.
const TILE_SECTIONS: [(&str, &str); 4] = [
    ("structures", "structure"),
    ("furniture", "furniture"),
    ("items", "item"),
    ("cables", "cable"),
];

/// How the terminal game draws each kind of thing, from the tile set in
/// `data`'s `tui/tiles.json`. Read loosely: the game itself checks the
/// file, so here anything that isn't as expected is skipped, and with no
/// file there are no glyphs (`draw` then shows `?`).
pub fn kind_glyphs(data: &Path) -> Vec<KindGlyph> {
    let text = fs::read_to_string(data.join("tui/tiles.json")).unwrap_or_default();
    let tiles: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let section = |name: &str| tiles.get(name).and_then(|s| s.as_object()).cloned();
    TILE_SECTIONS
        .into_iter()
        .flat_map(|(name, kind)| {
            let entries = section(name).into_iter().flatten();
            entries.filter_map(move |(id, entry)| {
                // Structures and furniture are `{ "glyph": "#", ... }`;
                // items and cables are just the glyph.
                let glyph = entry.get("glyph").unwrap_or(&entry).as_str()?.to_string();
                Some(KindGlyph { kind, id, glyph })
            })
        })
        .collect()
}

/// Whether `text` is a saved game rather than a map: saves begin with a
/// `"format"` tag.
pub fn is_save(text: &str) -> bool {
    let value: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    value.get("format").and_then(|f| f.as_str()) == Some(SAVE_FORMAT)
}

/// Reads a JSON map or save from its text. A map needs the content in
/// `data`; a save carries its own.
pub fn load_text(text: &str, data: &Path) -> Fallible<Loaded> {
    if is_save(text) {
        return Ok(Loaded::Save(Box::new(load_from_str(text)?)));
    }
    Ok(Loaded::Map(Box::new(parse_map(text, &content(data)?)?)))
}

/// Opens any ship file as a database: a `.db` file as it is, or a JSON map
/// or save turned into a database in memory.
pub fn open(path: &Path, data: &Path) -> Fallible<Connection> {
    if path.extension().is_some_and(|ext| ext == "db") {
        if !path.is_file() {
            return Err(format!("{}: no such ship database", path.display()).into());
        }
        return Ok(Connection::open(path)?);
    }
    let loaded = load_text(&read(path)?, data)?;
    Ok(export::in_memory(&loaded.ship(), &kind_glyphs(data))?)
}
