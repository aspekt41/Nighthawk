//! The layered parts of a map file: furniture drawn on its own layer, and
//! what's in each piece and on each floor tile listed by where it is.
//!
//! A deck's `rows` then only need to say what each tile *is* (a structure
//! and its material), and each layer says one thing:
//!
//! ```json
//! "furniture_legend": { "K": "locker", "c": { "furniture": "bunk", "turned": true } },
//! "decks": [ {
//!   "rows":      [ "#####", "#@..#", "#####" ],
//!   "furniture": [ "",      "  KK" ],
//!   "wiring":    [ "",      " ===" ],
//!   "stock": [ { "at": [3, 1], "contents": [ { "item": "screwdriver" } ] } ],
//!   "items": [ { "at": [2, 1], "items": [ { "item": "scrap", "count": 4 } ] } ]
//! } ]
//! ```
//!
//! So a locker is one character however it's stocked (no legend entry
//! per locker), furniture can stand on any floor, and a level editor can
//! write any map it can make. Maps that put furniture and items in their
//! `rows` legend still load as before; a map can use both.

use std::collections::{HashMap, HashSet};
use std::fmt;

use schemars::JsonSchema;
use serde::Deserialize;

use super::{
    DeckFile, Furnish, ItemSpec, ItemSpecError, MapError, MapFile, cut_into_pieces, make_items,
    to_i32,
};
use crate::content::Content;
use crate::furniture::Piece;
use crate::item::{FloorItem, ItemContext};
use crate::map::Map;
use crate::pos::Pos;

/// What a furniture-layer character stands for: a kind of furniture by id,
/// or one turned a quarter (`{ "furniture": "bunk", "turned": true }`).
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
pub(super) enum FurnitureEntry {
    Id(String),
    Turned(TurnedEntry),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct TurnedEntry {
    furniture: String,
    #[serde(default)]
    turned: bool,
}

/// What's inside the piece of furniture whose top-left tile is `at`
/// (`[column, row]` on the deck).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Stock {
    at: [usize; 2],
    contents: Vec<ItemSpec>,
}

impl Stock {
    /// Where it is, to move it (see [`super::shape`]).
    pub(super) fn at_mut(&mut self) -> &mut [usize; 2] {
        &mut self.at
    }
}

/// Items lying on the floor at `at` (`[column, row]` on the deck).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Lying {
    pub(super) at: [usize; 2],
    pub(super) items: Vec<ItemSpec>,
}

impl Lying {
    /// Where it is, to move it (see [`super::shape`]).
    pub(super) fn at_mut(&mut self) -> &mut [usize; 2] {
        &mut self.at
    }
}

/// A mistake in a map's layers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerError {
    /// A furniture legend key that isn't one character (or is a space).
    BadKey { key: String },
    /// A furniture legend entry naming furniture that doesn't exist.
    UnknownFurniture { glyph: char, furniture: String },
    /// A character in a furniture layer that isn't in its legend, or a
    /// furniture layer that goes past the edge of its deck.
    UnknownGlyph { glyph: char, at: Pos },
    /// Furniture, or items, at `at`, which isn't floor (or isn't on the map).
    NotFloor { at: Pos },
    /// Furniture drawn on its layer where the `rows` legend already stood
    /// some, or over where the player starts when it's in the way.
    InTheWay { at: Pos },
    /// A `stock` entry where no piece of furniture has its top-left tile.
    NoPiece { at: Pos },
    /// A mistake in an item list.
    Item { at: Pos, error: ItemSpecError },
    /// More stock than the furniture holds.
    TooFull {
        at: Pos,
        holds_ml: u32,
        contents_ml: u64,
    },
}

impl fmt::Display for LayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = |at: &Pos| format!("deck {}, row {}, column {}", at.z, at.y, at.x);
        match self {
            LayerError::BadKey { key } => write!(
                f,
                "furniture_legend key {key:?} must be one character, not a space"
            ),
            LayerError::UnknownFurniture { glyph, furniture } => {
                write!(
                    f,
                    "furniture_legend entry {glyph:?} is {furniture:?}, which isn't furniture"
                )
            }
            LayerError::UnknownGlyph { glyph, at } => {
                write!(
                    f,
                    "{}: furniture {glyph:?} is not in the furniture_legend, or is off the deck",
                    place(at)
                )
            }
            LayerError::NotFloor { at } => {
                write!(f, "{}: things can only stand on floor", place(at))
            }
            LayerError::InTheWay { at } => {
                write!(f, "{}: something else is already there", place(at))
            }
            LayerError::NoPiece { at } => {
                write!(f, "{}: stock, but no furniture starts here", place(at))
            }
            LayerError::Item { at, error } => write!(f, "{}: {error}", place(at)),
            LayerError::TooFull {
                at,
                holds_ml,
                contents_ml,
            } => write!(
                f,
                "{}: the stock takes {contents_ml} ml, but the furniture holds {holds_ml} ml",
                place(at)
            ),
        }
    }
}

/// Adds the layers to what the `rows` built: the furniture layer's pieces
/// join `pieces`, then the stock goes into them and the lying items join
/// `floor`. Both lists end up in reading order, as `rows` alone gives.
pub(super) fn lay(
    file: &MapFile,
    built: &mut super::Built,
    content: &Content,
    pieces: &mut Vec<Piece>,
) -> Result<(), MapError> {
    let (map, floor) = (&built.map, &mut built.floor_items);
    let legend = furniture_legend(&file.furniture_legend, content).map_err(MapError::Layer)?;
    let drawn = drawn_furniture(&file.decks, &legend, map).map_err(MapError::Layer)?;
    let layered = cut_into_pieces(&drawn, content)?;
    let taken: HashSet<Pos> = pieces.iter().flat_map(|p| tiles(p, content)).collect();
    let in_the_way =
        |p: &Pos| taken.contains(p) || blocks_start(*p, &built.starts, content, &layered);
    if let Some(at) = layered
        .iter()
        .flat_map(|p| tiles(p, content))
        .find(in_the_way)
    {
        return Err(MapError::Layer(LayerError::InTheWay { at }));
    }
    pieces.extend(layered);
    pieces.sort_by_key(|p| reading(p.at));
    stock(&file.decks, pieces, content).map_err(MapError::Layer)?;
    lying(&file.decks, map, content, floor).map_err(MapError::Layer)?;
    floor.sort_by_key(|f| reading(f.at));
    Ok(())
}

/// Whether `at` is where the player starts and a piece of `layered`
/// furniture that's in the way covers it.
fn blocks_start(at: Pos, starts: &[Pos], content: &Content, layered: &[Piece]) -> bool {
    let kinds = content.furniture();
    let solid = |p: &&Piece| !kinds[usize::from(p.kind)].walkable;
    starts.contains(&at)
        && layered
            .iter()
            .filter(solid)
            .any(|p| tiles(p, content).contains(&at))
}

/// A position's place in reading order: deck, then row, then column.
fn reading(p: Pos) -> (i32, i32, i32) {
    (p.z, p.y, p.x)
}

/// Every tile a piece covers.
fn tiles(piece: &Piece, content: &Content) -> Vec<Pos> {
    piece
        .tiles(&content.furniture()[usize::from(piece.kind)])
        .collect()
}

/// The furniture legend as what each character stands.
fn furniture_legend(
    legend: &HashMap<String, FurnitureEntry>,
    content: &Content,
) -> Result<HashMap<char, Furnish>, LayerError> {
    let mut glyphs = HashMap::new();
    for (key, entry) in legend {
        let mut chars = key.chars();
        let (Some(glyph), None) = (chars.next(), chars.next()) else {
            return Err(LayerError::BadKey { key: key.clone() });
        };
        let (id, turned) = match entry {
            FurnitureEntry::Id(id) => (id, false),
            FurnitureEntry::Turned(t) => (&t.furniture, t.turned),
        };
        let unknown = || LayerError::UnknownFurniture {
            glyph,
            furniture: id.clone(),
        };
        let kind = content.furniture_index(id).ok_or_else(unknown)?;
        let own = &content.furniture()[usize::from(kind)].material;
        let material = content.material_index(own).ok_or_else(unknown)?;
        if glyph == ' ' {
            return Err(LayerError::BadKey { key: key.clone() });
        }
        let furnish = Furnish {
            kind,
            material,
            turned,
            contents: Vec::new(),
        };
        glyphs.insert(glyph, furnish);
    }
    Ok(glyphs)
}

/// Every tile drawn on a furniture layer, in reading order, with its
/// character and what it stands there, ready to be cut into pieces.
fn drawn_furniture(
    decks: &[DeckFile],
    legend: &HashMap<char, Furnish>,
    map: &Map,
) -> Result<Vec<(Pos, char, Furnish)>, LayerError> {
    // Every drawn character with where it is, flattened from the three
    // nested loops (deck, row, column) into one list.
    let cells = decks.iter().enumerate().flat_map(|(z, deck)| {
        deck.furniture.iter().enumerate().flat_map(move |(y, row)| {
            let at = move |(x, glyph)| (Pos::new(to_i32(x), to_i32(y), to_i32(z)), glyph);
            row.chars().enumerate().map(at)
        })
    });
    let mut drawn = Vec::new();
    for (at, glyph) in cells.filter(|&(_, g)| g != ' ') {
        let furnish = legend.get(&glyph).filter(|_| map.in_bounds(at));
        let furnish = furnish.ok_or(LayerError::UnknownGlyph { glyph, at })?;
        if !map.get(at).is_some_and(|t| t.is_walkable()) {
            return Err(LayerError::NotFloor { at });
        }
        drawn.push((at, glyph, furnish.clone()));
    }
    Ok(drawn)
}

/// Puts each deck's stock into the pieces whose top-left tile it names.
fn stock(decks: &[DeckFile], pieces: &mut [Piece], content: &Content) -> Result<(), LayerError> {
    let ctx = ItemContext {
        types: content.item_types(),
        materials: content.materials(),
    };
    for (z, deck) in decks.iter().enumerate() {
        for entry in &deck.stock {
            let at = Pos::new(to_i32(entry.at[0]), to_i32(entry.at[1]), to_i32(z));
            let piece = pieces.iter_mut().find(|p| p.at == at);
            let piece = piece.ok_or(LayerError::NoPiece { at })?;
            let items = make_items(&entry.contents, content);
            piece
                .contents
                .extend(items.map_err(|error| LayerError::Item { at, error })?);
            let holds_ml = content.furniture()[usize::from(piece.kind)].holds_ml;
            let contents_ml: u64 = piece.contents.iter().map(|i| ctx.volume_ml(i)).sum();
            if contents_ml > u64::from(holds_ml) {
                return Err(LayerError::TooFull {
                    at,
                    holds_ml,
                    contents_ml,
                });
            }
        }
    }
    Ok(())
}

/// Lays each deck's lying items on its floor.
fn lying(
    decks: &[DeckFile],
    map: &Map,
    content: &Content,
    floor: &mut Vec<FloorItem>,
) -> Result<(), LayerError> {
    for (z, deck) in decks.iter().enumerate() {
        for entry in &deck.items {
            let at = Pos::new(to_i32(entry.at[0]), to_i32(entry.at[1]), to_i32(z));
            if !map.get(at).is_some_and(|t| t.is_walkable()) {
                return Err(LayerError::NotFloor { at });
            }
            let items = make_items(&entry.items, content);
            let items = items.map_err(|error| LayerError::Item { at, error })?;
            floor.extend(items.into_iter().map(|item| FloorItem { at, item }));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use serde_json::{Value, json};

    /// A 7 × 4 room, with its deck's layers set from `deck` and the map's
    /// furniture legend from `legend`.
    fn room(legend: Value, deck: Value) -> Result<crate::map_file::LoadedMap, MapError> {
        let mut base = json!({ "rows": [ "#######", "#@....#", "#.....#", "#######" ] });
        base.as_object_mut()
            .unwrap()
            .extend(deck.as_object().unwrap().clone());
        let map = json!({
            "id": "room", "name": "Room",
            "legend": { "#": "wall", ".": "floor", "x": { "structure": "floor", "furniture": "crate" } },
            "furniture_legend": legend, "decks": [ base ],
        });
        parse_map(&map.to_string())
    }

    fn layer_error(legend: Value, deck: Value) -> LayerError {
        let Err(MapError::Layer(error)) = room(legend, deck) else {
            unreachable!("a layer error");
        };
        assert_eq!(
            MapError::Layer(error.clone()).to_string(),
            error.to_string()
        );
        error
    }

    #[test]
    fn furniture_stock_and_items_on_their_own_layers_load() {
        let map = room(
            json!({ "B": "bench", "c": "cabinet", "t": { "furniture": "bench", "turned": true } }),
            json!({
                "furniture": [ "", "  BB t", "  c  t" ],
                "stock": [ { "at": [2, 2], "contents": [ { "item": "cell", "charge_percent": 50 } ] } ],
                "items": [ { "at": [4, 2], "items": [ { "item": "scrap", "count": 2 } ] },
                           { "at": [1, 2], "items": [ { "item": "scrap" } ] } ],
            }),
        );
        let map = map.unwrap();
        let at: Vec<Pos> = map.furniture.iter().map(|p| p.at).collect();
        assert_eq!(
            at,
            [Pos::new(2, 1, 0), Pos::new(5, 1, 0), Pos::new(2, 2, 0)],
            "reading order"
        );
        assert!(map.furniture[1].turned);
        assert_eq!(map.furniture[2].contents.len(), 1);
        let lying: Vec<Pos> = map.floor_items.iter().map(|f| f.at).collect();
        assert_eq!(
            lying,
            [Pos::new(1, 2, 0), Pos::new(4, 2, 0), Pos::new(4, 2, 0)]
        );
    }

    #[test]
    fn layers_and_rows_furniture_share_a_map_in_reading_order() {
        let mut deck = json!({ "furniture": [ "", "   c" ] });
        deck["rows"] = json!(["#######", "#@...x#", "#x....#", "#######"]);
        let map = room(json!({ "c": "cabinet" }), deck).unwrap();
        let at: Vec<Pos> = map.furniture.iter().map(|p| p.at).collect();
        assert_eq!(
            at,
            [Pos::new(3, 1, 0), Pos::new(5, 1, 0), Pos::new(1, 2, 0)]
        );
    }

    #[test]
    fn mistakes_in_the_furniture_legend_are_named() {
        for key in ["ab", " "] {
            let error = layer_error(json!({ key: "crate" }), json!({}));
            assert_eq!(
                error,
                LayerError::BadKey {
                    key: key.to_string()
                }
            );
            assert!(error.to_string().contains("one character"));
        }
        let error = layer_error(json!({ "q": "sofa" }), json!({}));
        assert_eq!(
            error,
            LayerError::UnknownFurniture {
                glyph: 'q',
                furniture: "sofa".into()
            }
        );
        assert!(error.to_string().contains("isn't furniture"));
    }

    #[test]
    fn mistakes_in_a_furniture_layer_say_where() {
        let legend = json!({ "c": "crate", "B": "bench" });
        let cases = [
            (
                json!({ "furniture": [ "", "  ?" ] }),
                LayerError::UnknownGlyph {
                    glyph: '?',
                    at: Pos::new(2, 1, 0),
                },
                "not in the furniture_legend",
            ),
            (
                json!({ "furniture": [ "", "       c" ] }),
                LayerError::UnknownGlyph {
                    glyph: 'c',
                    at: Pos::new(7, 1, 0),
                },
                "off the deck",
            ),
            (
                json!({ "furniture": [ "c" ] }),
                LayerError::NotFloor {
                    at: Pos::new(0, 0, 0),
                },
                "only stand on floor",
            ),
            (
                json!({ "furniture": [ "", " c" ] }),
                LayerError::InTheWay {
                    at: Pos::new(1, 1, 0),
                },
                "already there",
            ),
            (
                json!({ "rows": [ "#######", "#@.x..#", "#.....#", "#######" ], "furniture": [ "", "   c" ] }),
                LayerError::InTheWay {
                    at: Pos::new(3, 1, 0),
                },
                "already there",
            ),
        ];
        for (deck, expected, says) in cases {
            let error = layer_error(legend.clone(), deck);
            assert_eq!(error, expected);
            assert!(error.to_string().contains(says), "{error}");
        }
    }

    #[test]
    fn a_piece_half_drawn_on_its_layer_is_the_wrong_shape() {
        let error = room(
            json!({ "B": "bench" }),
            json!({ "furniture": [ "", "  B" ] }),
        );
        assert!(
            matches!(error, Err(MapError::FurnitureShape { .. })),
            "{error:?}"
        );
    }

    #[test]
    fn mistakes_in_stock_and_items_say_where() {
        let legend = json!({ "c": "cabinet" });
        let full = json!([ { "item": "suit" } ]);
        let cases = [
            (
                json!({ "stock": [ { "at": [3, 1], "contents": [] } ] }),
                "no furniture starts here",
            ),
            (
                json!({ "furniture": [ "", "   c" ], "stock": [ { "at": [3, 1], "contents": [ { "item": "pie" } ] } ] }),
                "pie",
            ),
            (
                json!({ "furniture": [ "", "   c" ], "stock": [ { "at": [3, 1], "contents": full } ] }),
                "holds 1000 ml",
            ),
            (
                json!({ "items": [ { "at": [0, 0], "items": [ { "item": "scrap" } ] } ] }),
                "only stand on floor",
            ),
            (
                json!({ "items": [ { "at": [2, 2], "items": [ { "item": "pie" } ] } ] }),
                "pie",
            ),
        ];
        for (deck, says) in cases {
            let error = layer_error(legend.clone(), deck);
            assert!(error.to_string().contains(says), "{says}: {error}");
        }
    }
}
