//! Maps written in ids alone: no drawn characters anywhere (the owner's
//! choice, D94). Each deck lists its tiles row by row as runs of
//! structure ids, its cable the same way, and its furniture and items by
//! where they are:
//!
//! ```json
//! { "id": "closet", "name": "Supply closet", "start": [1, 1, 0],
//!   "decks": [ {
//!     "tiles": [ [["bulkhead", 4]],
//!                [["bulkhead", 1], ["deck_plating", 2], ["bulkhead", 1]],
//!                [["bulkhead", 1], ["deck_plating", 2, "bone"], ["bulkhead", 1]],
//!                [["bulkhead", 4]] ],
//!     "cable": [ [], [[null, 1], ["cable", 2]] ],
//!     "furniture": [ { "at": [2, 2], "furniture": "locker",
//!                      "contents": [ { "item": "screwdriver" } ] } ],
//!     "items": [ { "at": [1, 1], "items": [ { "item": "scrap", "count": 4 } ] } ]
//!   } ] }
//! ```
//!
//! A run is `[structure, how many]`, or `[structure, how many, material]`
//! for a material other than the structure's own. A cable run is
//! `[cable, how many]`, with `null` for no cable. Every position in a
//! deck (`at`, and the `start`'s column and row) counts from the deck's
//! own top-left corner. How anything looks is the front-end's business:
//! the map only says what's where.
//!
//! [`super::write_map`] writes this format, so what the level editor saves
//! is in it. Maps drawn as rows of characters ([`super::MapFile`]) still
//! load: tests sketch small rooms that way.

use std::collections::HashSet;
use std::fmt;

use schemars::JsonSchema;
use serde::Deserialize;

use super::layers::{LayerError, Lying};
use super::{
    DeckAir, ItemSpec, ItemSpecError, LoadedMap, MapError, deck_air, make_items, to_i32, worn_items,
};
use crate::content::Content;
use crate::furniture::Piece;
use crate::item::{FloorItem, ItemContext};
use crate::map::{Map, Tile};
use crate::pos::Pos;
use crate::wear::CONDITION_FULL;

/// A map file in ids, exactly as written.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct IdsMapFile {
    /// Optional: the JSON Schema this file follows.
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    id: String,
    name: String,
    /// Where the player starts: `[column, row, deck]`, the column and row
    /// counted from that deck's top-left corner.
    start: [usize; 3],
    /// Optional: the structure everywhere the decks don't reach, like
    /// `"space"`. With it, decks can be different sizes, rows different
    /// lengths, and each deck can sit at an `origin`.
    #[serde(default)]
    outside: Option<String>,
    /// What the player starts out wearing.
    #[serde(default)]
    player_wears: Vec<ItemSpec>,
    /// The lines the log opens with on a new game on this map.
    #[serde(default)]
    intro: Vec<String>,
    /// Bottom to top: the first deck is deck 0.
    decks: Vec<IdsDeck>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct IdsDeck {
    /// Shown as the map's title on this deck ("Deck N" if left out).
    #[serde(default)]
    name: Option<String>,
    /// Starting pressure, percent of normal ship air (default 100).
    #[serde(default)]
    pressure: Option<u32>,
    /// Starting temperature in whole °C (default 20).
    #[serde(default)]
    temperature: Option<i32>,
    /// With the map's `outside`: where the deck's top-left corner sits,
    /// `[column, row]`.
    #[serde(default)]
    origin: Option<[usize; 2]>,
    /// Each row's structures, as runs.
    tiles: Vec<Vec<Run>>,
    /// Each row's cable, as runs (`null` for none). Rows after the last
    /// one listed, and tiles after a row's last run, have no cable.
    #[serde(default)]
    cable: Vec<Vec<CableRun>>,
    /// Each piece of furniture, at its top-left tile.
    #[serde(default)]
    furniture: Vec<Standing>,
    /// Items lying on the floor, by tile.
    #[serde(default)]
    items: Vec<Lying>,
}

/// A run of tiles: `[structure, how many]` or `[structure, how many,
/// material]`. `untagged` lets serde take whichever shape the JSON is.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum Run {
    Own(String, usize),
    Made(String, usize, String),
}

/// A run of cable: `[cable, how many]`, or `[null, how many]` for none.
#[derive(Deserialize, JsonSchema)]
struct CableRun(Option<String>, usize);

/// A piece of furniture at its top-left tile (`[column, row]`).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Standing {
    at: [usize; 2],
    furniture: String,
    /// Turned a quarter, swapping its width and height.
    #[serde(default)]
    turned: bool,
    /// What's inside it, if it holds things.
    #[serde(default)]
    contents: Vec<ItemSpec>,
}

/// A mistake in a map written in ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdsError {
    /// A run naming a structure, material or cable that doesn't exist.
    Unknown { deck: usize, row: usize, id: String },
    /// A run of no tiles.
    EmptyRun { deck: usize, row: usize },
    /// A row of a different width, or a deck of a different height, on a
    /// map with no `outside` to fill the difference.
    Size { deck: usize, row: usize },
    /// Cable past the end of its deck.
    CableOffDeck { deck: usize, row: usize },
    /// Furniture that doesn't exist.
    UnknownFurniture { at: Pos, id: String },
    /// The start isn't on the map, or isn't floor, or is inside furniture
    /// in the way.
    BadStart { at: Pos },
    /// A mistake in a piece of furniture or the items on a tile (see
    /// [`LayerError`]).
    Thing(LayerError),
}

impl fmt::Display for IdsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdsError::Unknown { deck, row, id } => {
                write!(
                    f,
                    "deck {deck}, row {row}: {id:?} isn't a structure, material or cable"
                )
            }
            IdsError::EmptyRun { deck, row } => {
                write!(f, "deck {deck}, row {row}: a run of 0 tiles")
            }
            IdsError::Size { deck, row } => write!(
                f,
                "deck {deck}, row {row}: every deck must be the same size, unless the map has an outside"
            ),
            IdsError::CableOffDeck { deck, row } => {
                write!(f, "deck {deck}, row {row}: cable past the edge of the deck")
            }
            IdsError::UnknownFurniture { at, id } => {
                write!(
                    f,
                    "deck {}, row {}, column {}: {id:?} isn't furniture",
                    at.z, at.y, at.x
                )
            }
            IdsError::BadStart { at } => write!(
                f,
                "the start, deck {}, row {}, column {}, must be floor you can stand on",
                at.z, at.y, at.x
            ),
            IdsError::Thing(e) => write!(f, "{e}"),
        }
    }
}

/// Whether `json` is a map written in ids rather than drawn: only those
/// have a top-level `start`.
pub(super) fn is_ids(json: &str) -> bool {
    let value: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    value.get("start").is_some()
}

/// A deck's tiles, as (structure, material) numbers, row by row.
type Grid = Vec<Vec<(u16, u16)>>;

/// Parses a map written in ids.
pub(super) fn parse(json: &str, content: &Content) -> Result<LoadedMap, MapError> {
    let file: IdsMapFile = serde_json::from_str(json).map_err(MapError::Json)?;
    let origins = origins(&file)?;
    let (map, deck_air) = build(&file, &origins, content)?;
    let furniture = furniture(&file, &origins, &map, content).map_err(MapError::Ids)?;
    let floor_items = lying(&file, &origins, &map, content).map_err(MapError::Ids)?;
    let start = start(&file, &origins, &map, (&furniture, content)).map_err(MapError::Ids)?;
    Ok(LoadedMap {
        deck_names: names(&file),
        worn: worn_items(&file.player_wears, content)?,
        id: file.id,
        name: file.name,
        map,
        player_start: start,
        content: content.clone(),
        floor_items,
        intro: file.intro,
        furniture,
        deck_air,
    })
}

/// The map's tiles, cable and air, with each deck at its origin.
fn build(
    file: &IdsMapFile,
    origins: &[(usize, usize)],
    content: &Content,
) -> Result<(Map, Vec<DeckAir>), MapError> {
    let grids = grids(file, content).map_err(MapError::Ids)?;
    let mut map = lay_tiles(file, &grids, origins, content).map_err(MapError::Ids)?;
    lay_cable(file, origins, &mut map, content).map_err(MapError::Ids)?;
    map.check_stairs().map_err(MapError::Stairs)?;
    map.set_solid_capacities(content.solid_capacities());
    let deck_air = all_air(file, &mut map)?;
    Ok((map, deck_air))
}

/// Every deck's tiles, with each id looked up.
fn grids(file: &IdsMapFile, content: &Content) -> Result<Vec<Grid>, IdsError> {
    let mut grids = Vec::new();
    for (z, deck) in file.decks.iter().enumerate() {
        let rows = deck.tiles.iter().enumerate();
        let grid = rows.map(|(y, runs)| row(runs, (z, y), content));
        grids.push(grid.collect::<Result<Grid, _>>()?);
    }
    Ok(grids)
}

/// One row of runs, expanded to a (structure, material) pair per tile.
fn row(
    runs: &[Run],
    (deck, row): (usize, usize),
    content: &Content,
) -> Result<Vec<(u16, u16)>, IdsError> {
    let unknown = |id: &str| IdsError::Unknown {
        deck,
        row,
        id: id.to_string(),
    };
    let mut tiles = Vec::new();
    for run in runs {
        let (id, count, material) = match run {
            Run::Own(id, n) => (id, *n, None),
            Run::Made(id, n, m) => (id, *n, Some(m)),
        };
        let structure = content.structure_index(id).ok_or_else(|| unknown(id))?;
        let own = &content.structures()[usize::from(structure)].material;
        let made = material.unwrap_or(own);
        let material = content.material_index(made).ok_or_else(|| unknown(made))?;
        if count == 0 {
            return Err(IdsError::EmptyRun { deck, row });
        }
        tiles.extend(std::iter::repeat_n((structure, material), count));
    }
    Ok(tiles)
}

/// Each deck's top-left corner on the map. An `origin` needs an `outside`.
fn origins(file: &IdsMapFile) -> Result<Vec<(usize, usize)>, MapError> {
    if let (None, Some(deck)) = (
        &file.outside,
        file.decks.iter().position(|d| d.origin.is_some()),
    ) {
        return Err(MapError::NeedsOutside { deck });
    }
    let origin = |d: &IdsDeck| d.origin.map_or((0, 0), |[x, y]| (x, y));
    Ok(file.decks.iter().map(origin).collect())
}

/// A new map the size of every deck at its origin, filled with `outside`
/// (if the map has one) and then each deck's tiles. Without `outside`,
/// every row of every deck must be as wide, and every deck as tall.
fn lay_tiles(
    file: &IdsMapFile,
    grids: &[Grid],
    origins: &[(usize, usize)],
    content: &Content,
) -> Result<Map, IdsError> {
    let outside = match &file.outside {
        Some(id) => Some(row(&[Run::Own(id.clone(), 1)], (0, 0), content)?[0]),
        None => None,
    };
    let (w, h) = box_size(grids, origins);
    if outside.is_none() {
        same_size(grids, (w, h))?;
    }
    let mut map = Map::filled(to_i32(w), to_i32(h), to_i32(grids.len()), Tile::default());
    let all: Vec<Pos> = map.positions().collect();
    for p in all.into_iter().filter(|_| outside.is_some()) {
        place(&mut map, p, outside.unwrap_or_default(), content);
    }
    // Every tile of every deck with where it goes, flattened from the
    // three nested loops (deck, row, column) into one list.
    let tiles = grids
        .iter()
        .zip(origins)
        .enumerate()
        .flat_map(|(z, (grid, &(ox, oy)))| {
            grid.iter().enumerate().flat_map(move |(y, tiles)| {
                let at =
                    move |(x, &tile)| (Pos::new(to_i32(ox + x), to_i32(oy + y), to_i32(z)), tile);
                tiles.iter().enumerate().map(at)
            })
        });
    for (p, tile) in tiles {
        place(&mut map, p, tile, content);
    }
    Ok(map)
}

/// Makes the tile at `p` structure `s` of material `m`.
fn place(map: &mut Map, p: Pos, (s, m): (u16, u16), content: &Content) {
    map.place(p, s, content.structures()[usize::from(s)].tile());
    map.set_material(p, m);
}

/// How wide and tall the map must be to hold every deck at its origin.
fn box_size(grids: &[Grid], origins: &[(usize, usize)]) -> (usize, usize) {
    let decks = grids.iter().zip(origins);
    let width =
        |(g, &(ox, _)): (&Grid, &(usize, usize))| ox + g.iter().map(Vec::len).max().unwrap_or(0);
    let height = |(g, &(_, oy)): (&Grid, &(usize, usize))| oy + g.len();
    let w = decks.clone().map(width).max().unwrap_or(0);
    (w, decks.map(height).max().unwrap_or(0))
}

/// `Ok` if every row is `w` wide and every deck `h` tall (and there's at
/// least one tile).
fn same_size(grids: &[Grid], (w, h): (usize, usize)) -> Result<(), IdsError> {
    for (deck, grid) in grids.iter().enumerate() {
        let short = grid.iter().position(|r| r.len() != w);
        let row = match (short, grid.len() == h && w > 0) {
            (Some(row), _) => row,
            (None, false) => grid.len(),
            (None, true) => continue,
        };
        return Err(IdsError::Size { deck, row });
    }
    Ok(())
}

/// Lays every deck's cable.
fn lay_cable(
    file: &IdsMapFile,
    origins: &[(usize, usize)],
    map: &mut Map,
    content: &Content,
) -> Result<(), IdsError> {
    for (z, (deck, &(ox, oy))) in file.decks.iter().zip(origins).enumerate() {
        for (y, runs) in deck.cable.iter().enumerate() {
            let at = |x: usize| Pos::new(to_i32(ox + x), to_i32(oy + y), to_i32(z));
            cable_row(runs, (z, y), at, map, content)?;
        }
    }
    Ok(())
}

/// Lays one row of cable runs, the tile at column `x` being `at(x)`.
fn cable_row(
    runs: &[CableRun],
    (deck, row): (usize, usize),
    at: impl Fn(usize) -> Pos,
    map: &mut Map,
    content: &Content,
) -> Result<(), IdsError> {
    let mut x = 0;
    for CableRun(id, count) in runs {
        let unknown = |id: &String| IdsError::Unknown {
            deck,
            row,
            id: id.clone(),
        };
        let kind = id
            .as_ref()
            .map(|id| content.cable_index(id).ok_or_else(|| unknown(id)));
        let kind = kind.transpose()?;
        for p in (x..x + count).map(&at) {
            if !map.in_bounds(p) {
                return Err(IdsError::CableOffDeck { deck, row });
            }
            map.set_cable(p, kind);
        }
        x += count;
    }
    Ok(())
}

/// Gives every deck its starting air.
fn all_air(file: &IdsMapFile, map: &mut Map) -> Result<Vec<DeckAir>, MapError> {
    let decks = file.decks.iter().enumerate();
    decks
        .map(|(z, d)| deck_air(map, z, d.pressure, d.temperature))
        .collect()
}

/// Each deck's name, or "Deck N".
fn names(file: &IdsMapFile) -> Vec<String> {
    let decks = file.decks.iter().enumerate();
    decks
        .map(|(z, d)| d.name.clone().unwrap_or_else(|| format!("Deck {z}")))
        .collect()
}

/// A deck position, `[column, row]` from deck `z`'s top-left, on the map.
fn on_map([x, y]: [usize; 2], z: usize, origins: &[(usize, usize)]) -> Pos {
    let (ox, oy) = origins[z];
    Pos::new(to_i32(ox + x), to_i32(oy + y), to_i32(z))
}

/// `Ok` if someone could stand at `at`.
fn floor(map: &Map, at: Pos) -> Result<(), LayerError> {
    match map.get(at).is_some_and(|t| t.is_walkable()) {
        true => Ok(()),
        false => Err(LayerError::NotFloor { at }),
    }
}

/// Every piece of furniture, in reading order, standing on free floor
/// with what's in it.
fn furniture(
    file: &IdsMapFile,
    origins: &[(usize, usize)],
    map: &Map,
    content: &Content,
) -> Result<Vec<Piece>, IdsError> {
    let mut pieces = Vec::new();
    let mut taken = HashSet::new();
    for (z, deck) in file.decks.iter().enumerate() {
        for standing in &deck.furniture {
            let at = on_map(standing.at, z, origins);
            let piece = piece(standing, at, content)?;
            stand(&piece, map, &mut taken, content).map_err(IdsError::Thing)?;
            pieces.push(piece);
        }
    }
    pieces.sort_by_key(|p| (p.at.z, p.at.y, p.at.x));
    Ok(pieces)
}

/// Checks `piece` stands on floor no other piece has `taken`, and takes it.
fn stand(
    piece: &Piece,
    map: &Map,
    taken: &mut HashSet<Pos>,
    content: &Content,
) -> Result<(), LayerError> {
    for p in piece.tiles(&content.furniture()[usize::from(piece.kind)]) {
        floor(map, p)?;
        // `HashSet::insert` returns false if `p` was already there.
        if !taken.insert(p) {
            return Err(LayerError::InTheWay { at: p });
        }
    }
    Ok(())
}

/// A new piece of furniture, in its kind's own material, with its
/// contents, which must fit.
fn piece(standing: &Standing, at: Pos, content: &Content) -> Result<Piece, IdsError> {
    let unknown = || IdsError::UnknownFurniture {
        at,
        id: standing.furniture.clone(),
    };
    let kind = content
        .furniture_index(&standing.furniture)
        .ok_or_else(unknown)?;
    let made = &content.furniture()[usize::from(kind)];
    let material = content.material_index(&made.material).ok_or_else(unknown)?;
    let thing = |error: ItemSpecError| IdsError::Thing(LayerError::Item { at, error });
    let contents = make_items(&standing.contents, content).map_err(thing)?;
    let ctx = ItemContext {
        types: content.item_types(),
        materials: content.materials(),
    };
    let contents_ml: u64 = contents.iter().map(|i| ctx.volume_ml(i)).sum();
    if contents_ml > u64::from(made.holds_ml) {
        let holds_ml = made.holds_ml;
        return Err(IdsError::Thing(LayerError::TooFull {
            at,
            holds_ml,
            contents_ml,
        }));
    }
    Ok(Piece {
        kind,
        material,
        at,
        turned: standing.turned,
        contents,
        stored_j: 0,
        condition: CONDITION_FULL,
    })
}

/// Every item lying on the floor, in reading order.
fn lying(
    file: &IdsMapFile,
    origins: &[(usize, usize)],
    map: &Map,
    content: &Content,
) -> Result<Vec<FloorItem>, IdsError> {
    let mut floor_items = Vec::new();
    for (z, deck) in file.decks.iter().enumerate() {
        for lying in &deck.items {
            let at = on_map(lying.at, z, origins);
            floor(map, at).map_err(IdsError::Thing)?;
            let items = make_items(&lying.items, content);
            let items = items.map_err(|error| IdsError::Thing(LayerError::Item { at, error }))?;
            floor_items.extend(items.into_iter().map(|item| FloorItem { at, item }));
        }
    }
    floor_items.sort_by_key(|f| (f.at.z, f.at.y, f.at.x));
    Ok(floor_items)
}

/// Where the player starts: on the map, on floor, and not inside
/// furniture that's in the way.
fn start(
    file: &IdsMapFile,
    origins: &[(usize, usize)],
    map: &Map,
    (pieces, content): (&[Piece], &Content),
) -> Result<Pos, IdsError> {
    let [x, y, z] = file.start;
    let bad = || IdsError::BadStart {
        at: Pos::new(to_i32(x), to_i32(y), to_i32(z)),
    };
    let at = origins
        .get(z)
        .map(|_| on_map([x, y], z, origins))
        .ok_or_else(bad)?;
    let kinds = content.furniture();
    let blocked = pieces.iter().any(|p| {
        let kind = &kinds[usize::from(p.kind)];
        !kind.walkable && p.tiles(kind).any(|t| t == at)
    });
    match map.get(at).is_some_and(|t| t.is_walkable()) && !blocked {
        true => Ok(at),
        false => Err(bad()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use serde_json::{Value, json};

    /// A 4 × 3 room on one deck, the player at (1, 1), changed by `change`.
    fn room(change: impl FnOnce(&mut Value)) -> Result<LoadedMap, MapError> {
        let mut map = json!({
            "id": "room", "name": "Room", "start": [1, 1, 0],
            "decks": [ { "tiles": [
                [["wall", 4]],
                [["wall", 1], ["floor", 2], ["wall", 1]],
                [["wall", 4]],
            ] } ],
        });
        change(&mut map);
        parse_map(&map.to_string())
    }

    /// A change made to a test map, and what its error should say.
    type Case = (Box<dyn FnOnce(&mut Value)>, &'static str);

    /// A change made to a test map, as a plain function, and what its
    /// error should say.
    type Plain = (fn(&mut Value), &'static str);

    /// The error `change` makes, and its message.
    fn error(change: impl FnOnce(&mut Value)) -> (IdsError, String) {
        match room(change) {
            Err(MapError::Ids(e)) => {
                let text = MapError::Ids(e.clone()).to_string();
                (e, text)
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_map_in_ids_loads_with_materials_cable_furniture_and_items() {
        let map = room(|m| {
            let deck = &mut m["decks"][0];
            deck["tiles"][1] = json!([
                ["wall", 1],
                ["floor", 1],
                ["floor", 1, "hard_alloy"],
                ["wall", 1]
            ]);
            deck["cable"] = json!([[], [[null, 1], ["cable", 2]]]);
            deck["furniture"] = json!([{ "at": [2, 1], "furniture": "cabinet",
                                         "contents": [{ "item": "cell" }] }]);
            deck["items"] = json!([{ "at": [1, 1], "items": [{ "item": "scrap", "count": 2 }] }]);
            deck["pressure"] = json!(50);
        })
        .unwrap();
        let p = Pos::new(2, 1, 0);
        assert_eq!(map.map.material_index(p), Some(1));
        assert!(map.map.cable_at(p).is_some() && map.map.cable_at(Pos::new(0, 1, 0)).is_none());
        assert_eq!(map.furniture[0].contents.len(), 1);
        assert_eq!(map.floor_items.len(), 2);
        assert_eq!(map.deck_air[0].pressure_percent, 50);
        assert_eq!(map.deck_names[0], "Deck 0");
    }

    #[test]
    fn unknown_ids_and_empty_runs_say_where() {
        let cases: [Plain; 4] = [
            (
                |m| m["decks"][0]["tiles"][0] = json!([["moat", 4]]),
                "\"moat\" isn't a structure",
            ),
            (
                |m| m["decks"][0]["tiles"][0] = json!([["wall", 4, "cheese"]]),
                "\"cheese\"",
            ),
            (
                |m| m["decks"][0]["cable"] = json!([[["string", 1]]]),
                "\"string\"",
            ),
            (
                |m| m["decks"][0]["tiles"][0] = json!([["wall", 4], ["wall", 0]]),
                "a run of 0 tiles",
            ),
        ];
        for (change, says) in cases {
            let (_, text) = error(change);
            assert!(
                text.starts_with("deck 0, row 0") && text.contains(says),
                "{text}"
            );
        }
    }

    #[test]
    fn without_an_outside_every_row_and_deck_is_the_same_size() {
        let cases: [fn(&mut Value); 3] = [
            |m| m["decks"][0]["tiles"][2] = json!([["wall", 3]]),
            |m| {
                m["decks"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({ "tiles": [[["wall", 4]]] }))
            },
            |m| m["decks"][0]["tiles"] = json!([[]]),
        ];
        for change in cases {
            let (e, text) = error(change);
            assert!(matches!(e, IdsError::Size { .. }), "{e:?}");
            assert!(text.contains("unless the map has an outside"), "{text}");
        }
    }

    #[test]
    fn with_an_outside_decks_can_differ_and_sit_at_an_origin() {
        let map = room(|m| {
            m["outside"] = json!("space");
            m["decks"][0]["origin"] = json!([1, 0]);
            m["decks"][0]["tiles"][2] = json!([["wall", 2]]);
        })
        .unwrap();
        assert_eq!((map.map.width(), map.map.height()), (5, 3));
        assert_eq!(
            map.player_start,
            Pos::new(2, 1, 0),
            "the start moves with its deck"
        );
        let space = map.content.structure_index("space");
        assert_eq!(
            map.map.structure_index(Pos::new(4, 2, 0)),
            space,
            "after a short row"
        );
        let error = room(|m| m["decks"][0]["origin"] = json!([1, 0])).unwrap_err();
        assert!(matches!(error, MapError::NeedsOutside { deck: 0 }));
        assert!(room(|m| m["outside"] = json!("moat")).is_err());
    }

    #[test]
    fn cable_past_the_deck_is_an_error() {
        let (e, text) = error(|m| m["decks"][0]["cable"] = json!([[["cable", 5]]]));
        assert_eq!(e, IdsError::CableOffDeck { deck: 0, row: 0 });
        assert!(text.contains("past the edge"), "{text}");
    }

    #[test]
    fn mistakes_with_furniture_and_items_say_where() {
        let furniture = |list: Value| move |m: &mut Value| m["decks"][0]["furniture"] = list;
        let items = |list: Value| move |m: &mut Value| m["decks"][0]["items"] = list;
        let at = "deck 0, row 1, column";
        let cases: [Case; 6] = [
            (
                Box::new(furniture(json!([{ "at": [1, 1], "furniture": "sofa" }]))),
                "\"sofa\" isn't furniture",
            ),
            (
                Box::new(furniture(json!([{ "at": [0, 1], "furniture": "crate" }]))),
                "only stand on floor",
            ),
            (
                Box::new(furniture(json!([{ "at": [1, 1], "furniture": "stool" },
                                       { "at": [1, 1], "furniture": "stool" }]))),
                "already there",
            ),
            (
                Box::new(furniture(json!([{ "at": [2, 1], "furniture": "cabinet",
                                         "contents": [{ "item": "suit" }] }]))),
                "holds 1000 ml",
            ),
            (
                Box::new(furniture(json!([{ "at": [2, 1], "furniture": "cabinet",
                                         "contents": [{ "item": "pie" }] }]))),
                "pie",
            ),
            (
                Box::new(items(
                    json!([{ "at": [1, 1], "items": [{ "item": "pie" }] }]),
                )),
                "pie",
            ),
        ];
        for (change, says) in cases {
            let (_, text) = error(change);
            assert!(
                text.starts_with(at) && text.contains(says),
                "{says}: {text}"
            );
        }
        let (_, text) = error(items(
            json!([{ "at": [0, 0], "items": [{ "item": "scrap" }] }]),
        ));
        assert!(text.contains("only stand on floor"), "{text}");
    }

    #[test]
    fn the_start_must_be_floor_free_of_furniture_in_the_way() {
        let cases: [fn(&mut Value); 3] = [
            |m| m["start"] = json!([0, 0, 0]),
            |m| m["start"] = json!([1, 1, 5]),
            |m| m["decks"][0]["furniture"] = json!([{ "at": [1, 1], "furniture": "crate" }]),
        ];
        for change in cases {
            let (e, text) = error(change);
            assert!(matches!(e, IdsError::BadStart { .. }), "{e:?}");
            assert!(text.contains("must be floor you can stand on"), "{text}");
        }
        let stool =
            room(|m| m["decks"][0]["furniture"] = json!([{ "at": [1, 1], "furniture": "stool" }]));
        assert!(stool.is_ok(), "a stool doesn't get in the way");
    }

    #[test]
    fn a_decks_air_and_what_the_player_wears_are_checked() {
        let hot = room(|m| m["decks"][0]["temperature"] = json!(900)).unwrap_err();
        assert!(matches!(hot, MapError::BadTemperature { .. }));
        let worn = room(|m| m["player_wears"] = json!([{ "item": "scrap" }])).unwrap_err();
        assert!(matches!(worn, MapError::Wearing(_)));
        let typo = room(|m| m["stat"] = json!(1)).unwrap_err();
        assert!(matches!(typo, MapError::Json(_)));
    }
}
