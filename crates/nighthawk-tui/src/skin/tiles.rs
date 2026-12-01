//! The tile set (`data/tui/tiles.json`): the character and colour this
//! front-end draws each structure, piece of furniture, item and kind of
//! cable with, and the colour of each material.
//!
//! ```json
//! { "structures": { "bulkhead": { "glyph": "#" },
//!                   "door": { "glyph": "+", "colour": "light_red" } },
//!   "furniture": { "locker": { "glyph": "{", "colour": "light_red" } },
//!   "items": { "scrap": "*" },
//!   "cables": { "cable": "=" },
//!   "materials": { "steel": "grey" } }
//! ```
//!
//! A structure or piece of furniture may have its own colour; without one
//! it's drawn in the colour for what it is (a solid wall takes its
//! material's). Items take their material's colour, and cables the power
//! overlay's.

use std::collections::{BTreeMap, HashMap};

use nighthawk_sim::Content;
use ratatui::style::Color;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{check_ids, one_char, unique};

/// The colours the tile set can use. A short fixed list rather than any
/// colour at all, so every terminal can show them (decision D16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Colour {
    White,
    Grey,
    DarkGrey,
    Red,
    Yellow,
    Green,
    Cyan,
    Blue,
    Magenta,
    /// Doors, so they stand out from the walls around them.
    LightRed,
}

impl Colour {
    /// The terminal's colour for it.
    pub fn color(self) -> Color {
        match self {
            Colour::White => Color::White,
            Colour::Grey => Color::Gray,
            Colour::DarkGrey => Color::DarkGray,
            Colour::Red => Color::Red,
            Colour::Yellow => Color::Yellow,
            Colour::Green => Color::Green,
            Colour::Cyan => Color::Cyan,
            Colour::Blue => Color::Blue,
            Colour::Magenta => Color::Magenta,
            Colour::LightRed => Color::LightRed,
        }
    }
}

/// How one structure or piece of furniture is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub glyph: char,
    /// Its own colour, if it has one.
    pub colour: Option<Colour>,
}

impl Tile {
    /// What's drawn for something the tile set doesn't know (a saved game
    /// whose content has a thing the data folder's tile set lacks).
    pub const UNKNOWN: Tile = Tile {
        glyph: '?',
        colour: None,
    };
}

/// The whole tile set, by content id.
#[derive(Debug, Clone, Default)]
pub struct TileSet {
    structures: HashMap<String, Tile>,
    furniture: HashMap<String, Tile>,
    items: HashMap<String, char>,
    cables: HashMap<String, char>,
    materials: HashMap<String, Colour>,
}

impl TileSet {
    /// How the structure `id` is drawn.
    pub fn structure(&self, id: &str) -> Tile {
        self.structures.get(id).copied().unwrap_or(Tile::UNKNOWN)
    }

    /// How the furniture `id` is drawn, on every tile it covers.
    pub fn furniture(&self, id: &str) -> Tile {
        self.furniture.get(id).copied().unwrap_or(Tile::UNKNOWN)
    }

    /// The character an item of type `id` is drawn with, lying on the
    /// floor.
    pub fn item(&self, id: &str) -> char {
        self.items.get(id).copied().unwrap_or(Tile::UNKNOWN.glyph)
    }

    /// The character the power overlay and the editor draw the cable `id`
    /// with.
    pub fn cable(&self, id: &str) -> char {
        self.cables.get(id).copied().unwrap_or(Tile::UNKNOWN.glyph)
    }

    /// The colour of the material `id`, if the tile set has one for it.
    pub fn material(&self, id: &str) -> Option<Colour> {
        self.materials.get(id).copied()
    }

    /// Parses `data/tui/tiles.json` and checks it against `content`: an
    /// entry for every structure, piece of furniture, item, cable and
    /// material, none for anything else, and one character per glyph.
    pub fn parse(text: &str, content: &Content) -> Result<TileSet, String> {
        let file: TilesFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        file.check_ids(content)?;
        Ok(TileSet {
            structures: tiles(&file.structures, "structure")?,
            furniture: tiles(&file.furniture, "furniture")?,
            items: glyphs(&file.items, "item")?,
            cables: glyphs(&file.cables, "cable")?,
            materials: file.materials.into_iter().collect(),
        })
    }
}

impl TilesFile {
    /// Checks there's an entry for everything in `content`, and nothing
    /// else.
    fn check_ids(&self, content: &Content) -> Result<(), String> {
        let structures = content.structures().iter().map(|s| s.id.as_str());
        check_ids(
            "structure",
            "structures",
            self.structures.keys(),
            structures,
            "tile",
        )?;
        let furniture = content.furniture().iter().map(|f| f.id.as_str());
        check_ids(
            "furniture",
            "furniture",
            self.furniture.keys(),
            furniture,
            "tile",
        )?;
        let items = content.item_types().iter().map(|i| i.id.as_str());
        check_ids("item", "items", self.items.keys(), items, "tile")?;
        let cables = content.cables().iter().map(|c| c.id.as_str());
        check_ids("cable", "cables", self.cables.keys(), cables, "tile")?;
        let materials = content.materials().iter().map(|m| m.id.as_str());
        check_ids(
            "material",
            "materials",
            self.materials.keys(),
            materials,
            "colour",
        )
    }
}

/// A section of structures or furniture, each with its glyph checked.
fn tiles(
    entries: &BTreeMap<String, TileEntry>,
    kind: &str,
) -> Result<HashMap<String, Tile>, String> {
    entries
        .iter()
        .map(|(id, entry)| {
            let glyph = one_char(&entry.glyph, || format!("{kind} {id:?}'s glyph"))?;
            let tile = Tile {
                glyph,
                colour: entry.colour,
            };
            Ok((id.clone(), tile))
        })
        .collect()
}

/// A section of items or cables, each a glyph checked to be one character.
fn glyphs(entries: &BTreeMap<String, String>, kind: &str) -> Result<HashMap<String, char>, String> {
    entries
        .iter()
        .map(|(id, glyph)| {
            Ok((
                id.clone(),
                one_char(glyph, || format!("{kind} {id:?}'s glyph"))?,
            ))
        })
        .collect()
}

/// `data/tui/tiles.json` as written: a section per kind of content, each
/// an object from content ids to how they're drawn.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TilesFile {
    /// Optional: the JSON Schema this file follows, so editors can check
    /// it as you type (`"$schema": "schema/tiles.schema.json"`).
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    /// How each structure (`data/structures/`) is drawn, by id.
    #[serde(deserialize_with = "unique")]
    structures: BTreeMap<String, TileEntry>,
    /// How each kind of furniture (`data/furniture/`) is drawn, by id.
    #[serde(deserialize_with = "unique")]
    furniture: BTreeMap<String, TileEntry>,
    /// The character each item (`data/items/`) is drawn with, lying on
    /// the floor, by id. Items take their material's colour.
    #[serde(deserialize_with = "unique")]
    items: BTreeMap<String, String>,
    /// The character each kind of cable (`data/cables/`) is drawn with on
    /// the power overlay, by id.
    #[serde(deserialize_with = "unique")]
    cables: BTreeMap<String, String>,
    /// The colour of each material (`data/materials/`), by id: what walls
    /// and items made of it are drawn in.
    #[serde(deserialize_with = "unique")]
    materials: BTreeMap<String, Colour>,
}

/// How one structure or kind of furniture is drawn.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TileEntry {
    /// The one character the map draws it with (furniture: on every tile
    /// it covers).
    glyph: String,
    /// Optional: the colour to draw it in. Left out, a structure takes the
    /// usual colour for what it is (a solid wall its material's), and
    /// furniture its material's.
    #[serde(default)]
    colour: Option<Colour>,
}

/// The file's JSON Schema.
#[cfg(test)]
pub(super) fn schema() -> schemars::Schema {
    schemars::schema_for!(TilesFile)
}
