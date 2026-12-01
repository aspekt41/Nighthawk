//! How this front-end shows the content and lets you act on it: its tile
//! set (`data/tui/tiles.json`) and its action keys (`data/tui/keys.json`).
//!
//! The sim knows what each thing *is* (a bulkhead, a locker, a cutter, the
//! action "cut") by its content id, and nothing about how it looks or
//! which key does it. The ids are the vocabulary the two sides share: the
//! sim says "a `bulkhead` stands here", and the tile set says a bulkhead
//! is a grey `#`. Another front-end (graphical tiles, say) would bring its
//! own tile set and keys and change nothing in the sim.
//!
//! Both files are checked against the content when the game starts, the
//! same way the sim checks its own files: every id must have an entry,
//! every entry must name an id that exists, and nothing may be listed
//! twice. A mistake stops the game before the terminal changes, with a
//! message naming the file and the id.

mod action_keys;
mod tiles;

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

use nighthawk_sim::Content;
use serde::de::{Deserialize, Deserializer, Error, MapAccess, Visitor};

pub use action_keys::ActionKeys;
pub use tiles::{Colour, Tile, TileSet};

/// The tile set and the action keys, loaded together.
#[derive(Debug, Clone)]
pub struct Skin {
    pub tiles: TileSet,
    pub keys: ActionKeys,
}

/// A mistake in one of the two files: which file, and what's wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinError {
    /// The file's name in `data/tui/`, like `"tiles.json"`.
    pub file: &'static str,
    pub message: String,
}

impl fmt::Display for SkinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "data/tui/{}: {}", self.file, self.message)
    }
}

impl Skin {
    /// The file names in `data/tui/`.
    pub const TILES_FILE: &'static str = "tiles.json";
    pub const KEYS_FILE: &'static str = "keys.json";

    /// Parses both files' text and checks them against `content`.
    pub fn parse(tiles: &str, keys: &str, content: &Content) -> Result<Skin, SkinError> {
        let in_file = |file| move |message| SkinError { file, message };
        Ok(Skin {
            tiles: TileSet::parse(tiles, content).map_err(in_file(Skin::TILES_FILE))?,
            keys: ActionKeys::parse(keys, content).map_err(in_file(Skin::KEYS_FILE))?,
        })
    }

    /// The shipped tile set and keys, from the repository's `data/tui/`,
    /// for tests. Loaded once and shared, since many tests draw screens.
    #[cfg(test)]
    pub fn shipped() -> &'static Skin {
        // `OnceLock` holds a value made the first time it's asked for;
        // later calls get the same one.
        static SHIPPED: std::sync::OnceLock<Skin> = std::sync::OnceLock::new();
        SHIPPED.get_or_init(|| crate::content::load_start(None).expect("data/ loads").1)
    }
}

/// Checks a section of one of the files against the content: every id
/// in `ids` (the content's) has an entry in `listed`, or it's "`kind` "x"
/// has no `missing`"; and every entry is one of `ids`, or it's "`section`
/// lists "x", but there's no such `kind`".
fn check_ids<'a>(
    kind: &str,
    section: &str,
    listed: impl Iterator<Item = &'a String> + Clone,
    ids: impl Iterator<Item = &'a str> + Clone,
    missing: &str,
) -> Result<(), String> {
    // `Clone` on the iterators lets each search start again from the top.
    if let Some(id) = ids.clone().find(|id| !listed.clone().any(|l| l == id)) {
        return Err(format!("{kind} {id:?} has no {missing}"));
    }
    match listed.into_iter().find(|l| !ids.clone().any(|id| id == *l)) {
        Some(stray) => Err(format!(
            "{section} lists {stray:?}, but there's no such {kind}"
        )),
        None => Ok(()),
    }
}

/// The one character `text` is, or a message saying it should be.
fn one_char(text: &str, what: impl FnOnce() -> String) -> Result<char, String> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(format!("{} is {text:?}, which isn't one character", what())),
    }
}

/// Reads a JSON object of ids (`{ "bulkhead": ..., "door": ... }`) into a
/// map, refusing an id listed twice. Plain serde keeps the last of two
/// entries without a word, so a copied line whose id wasn't changed
/// would quietly replace the first. Used with
/// `#[serde(deserialize_with = "unique")]` on a field.
fn unique<'de, D, V>(deserializer: D) -> Result<BTreeMap<String, V>, D::Error>
where
    D: Deserializer<'de>,
    V: Deserialize<'de>,
{
    deserializer.deserialize_map(UniqueIds(PhantomData))
}

/// How [`unique`] reads the object. Serde reads a map by handing its
/// entries to a `Visitor` one by one. `PhantomData<V>` lets the visitor be
/// generic over the value type without holding one.
struct UniqueIds<V>(PhantomData<V>);

impl<'de, V: Deserialize<'de>> Visitor<'de> for UniqueIds<V> {
    type Value = BTreeMap<String, V>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object with an entry for each id")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
        let mut map = BTreeMap::new();
        while let Some((id, value)) = entries.next_entry::<String, V>()? {
            if map.contains_key(&id) {
                return Err(A::Error::custom(format!("{id:?} is listed twice")));
            }
            map.insert(id, value);
        }
        Ok(map)
    }
}

/// The JSON Schemas for the two files, generated from the types that read
/// them, as `(file name in data/tui/schema/, text)`: see the test that
/// keeps the copies on disk up to date.
#[cfg(test)]
fn schemas() -> Vec<(String, String)> {
    let pretty = |schema: schemars::Schema| {
        serde_json::to_string_pretty(&schema).expect("a schema is valid JSON") + "\n"
    };
    vec![
        ("tiles.schema.json".into(), pretty(tiles::schema())),
        ("keys.schema.json".into(), pretty(action_keys::schema())),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tui_dir() -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/tui")
    }

    #[test]
    fn the_shipped_tile_set_and_keys_fit_the_shipped_content() {
        let skin = Skin::shipped();
        assert_eq!(skin.tiles.structure("bulkhead").glyph, '#');
        assert_eq!(skin.keys.key("cut"), Some('x'));
    }

    #[test]
    fn errors_name_the_file_in_data_tui() {
        let error = SkinError {
            file: Skin::KEYS_FILE,
            message: "oops".into(),
        };
        assert_eq!(error.to_string(), "data/tui/keys.json: oops");
    }

    #[test]
    fn an_id_listed_twice_is_refused() {
        let content = crate::content::load_start(None).unwrap().0.content;
        let text = std::fs::read_to_string(tui_dir().join("keys.json")).unwrap();
        let twice = text.replace(r#""close": "c""#, r#""open": "c""#);
        let error = Skin::parse("", &twice, &content).unwrap_err();
        // The tile set is read first, and it's empty here.
        assert_eq!(error.file, Skin::TILES_FILE);
        let tiles = std::fs::read_to_string(tui_dir().join("tiles.json")).unwrap();
        let error = Skin::parse(&tiles, &twice, &content).unwrap_err();
        assert_eq!(error.file, Skin::KEYS_FILE);
        assert!(
            error.message.contains(r#""open" is listed twice"#),
            "{error}"
        );
    }

    #[test]
    fn the_schemas_in_data_tui_schema_are_up_to_date() {
        // Reading an environment variable is fine; only setting one needs
        // `unsafe`. When it's set, write the schemas instead of checking.
        let write = std::env::var_os("NIGHTHAWK_WRITE_SCHEMAS").is_some();
        let dir = tui_dir().join("schema");
        for (name, text) in schemas() {
            let path = dir.join(&name);
            if write {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(&path, &text).unwrap();
            }
            let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                on_disk == text,
                "data/tui/schema/{name} is out of date; regenerate with\n  \
                 NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-tui schemas"
            );
        }
    }

    #[test]
    fn each_file_names_its_schema() {
        for (file, schema) in [("tiles.json", "tiles"), ("keys.json", "keys")] {
            let text = std::fs::read_to_string(tui_dir().join(file)).unwrap();
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            let expected = format!("schema/{schema}.schema.json");
            assert_eq!(value["$schema"].as_str(), Some(expected.as_str()));
        }
    }
}
