//! Writing a map back out as map-file text: the other half of
//! [`super::parse_map`], straight from the map in memory.
//!
//! A level editor changes a [`LoadedMap`] and saves it with
//! [`write_map`]. The promise, tested on every shipped map, is that
//! `parse_map(write_map(map))` gives back exactly `map`.
//!
//! Given the text the map was loaded from (`like`), every legend
//! character it used keeps its meaning, entries are kept in its order, and
//! the new text differs from it only where the map does, so a saved edit
//! makes a small diff.

mod items;
mod layers;
mod legend;
mod text;

use std::collections::{HashMap, HashSet};
use std::fmt;

use super::{DeckAir, LoadedMap, PLAYER_START};
use crate::pos::Pos;
use legend::{Key, Legends, Like};

/// Why a map can't be written.
#[derive(Debug)]
pub enum WriteError {
    /// The `like` text isn't JSON with a map's shape.
    Like(serde_json::Error),
    /// Something a map file has no way to say, like a locker made of
    /// another material or a lamp switched on.
    Undrawable(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Like(e) => write!(f, "the older map text isn't a map: {e}"),
            WriteError::Undrawable(why) => write!(f, "a map file can't say this: {why}"),
        }
    }
}

impl std::error::Error for WriteError {}

/// What's on each tile: `tiles[z][y][x]`, and the cable through it.
struct Drawing {
    tiles: Vec<Vec<Vec<Key>>>,
    cables: Vec<Vec<Vec<Option<String>>>>,
    /// Where each deck's drawing starts on the map, `(column, row)`: not
    /// `(0, 0)` once [`crop`] has cut the space from around it.
    origins: Vec<(usize, usize)>,
}

/// The text of a map file that loads as `map`. `like` is the text it was
/// loaded from, if there is one, to keep its legend characters.
pub fn write_map(map: &LoadedMap, like: Option<&str>) -> Result<String, WriteError> {
    write(map, like, false)
}

/// The text of a map file that loads as `map`, with its furniture, stock
/// and items on layers of their own (see the `layers` module), whatever
/// `like` did.
pub fn write_layered_map(map: &LoadedMap, like: Option<&str>) -> Result<String, WriteError> {
    write(map, like, true)
}

/// Writes `map`, in layers if `layered` or if it needs them.
fn write(map: &LoadedMap, like: Option<&str>, layered: bool) -> Result<String, WriteError> {
    let like: Like = match like {
        Some(text) => serde_json::from_str(text).map_err(WriteError::Like)?,
        None => Like::default(),
    };
    // Layers if asked, if the older text had them, or if the furniture
    // can't be drawn in `rows` alone.
    let layered = layered || like.is_layered() || needs_layers(map);
    let mut drawing = draw(map, !layered)?;
    let outside = like.outside(&map.content);
    crop(&mut drawing, outside.as_ref(), map.player_start);
    let layered = match layered {
        true => Some(layers::layer(map, &like, &drawing.origins)?),
        false => None,
    };
    let used = used_keys(&drawing, map.player_start);
    let legends = legend::choose(&used, &like, &map.content);
    let mut parts = head(map, &like, &drawing, &legends);
    parts.extend(more_legends(outside.as_ref(), layered.as_ref()));
    let wiring = wiring_legend(&drawing, &like);
    parts.extend(tail(map, &wiring)?);
    let decks: Vec<String> = (0..map.deck_names.len())
        .map(|z| {
            let own = layered.as_ref().map(|l| &l.decks[z]);
            deck_text(map, z, (&drawing, own), &legends, &wiring)
        })
        .collect();
    parts.push(format!("  \"decks\": [\n{}\n  ]", decks.join(",\n")));
    Ok(format!("{{\n{}\n}}\n", parts.join(",\n")))
}

/// The file's first lines: its schema, id, name and legend (with `@`
/// first).
fn head(map: &LoadedMap, like: &Like, drawing: &Drawing, legends: &Legends) -> Vec<String> {
    let start = map.player_start;
    let (ox, oy) = drawing.origins[index(start.z)];
    let deck = &drawing.tiles[index(start.z)];
    let at_start = &deck[index(start.y) - oy][index(start.x) - ox];
    let mut shared = vec![(PLAYER_START, text::entry(at_start))];
    shared.extend(text::key_legend(&legends.shared));
    vec![
        format!("  \"$schema\": {}", text::quote(like.schema())),
        format!("  \"id\": {}", text::quote(&map.id)),
        format!("  \"name\": {}", text::quote(&map.name)),
        text::legend("legend", &shared, "  "),
    ]
}

/// The `outside` line and the furniture legend, if the map has them.
fn more_legends(outside: Option<&Key>, layered: Option<&layers::Layered>) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(key) = outside {
        parts.push(format!("  \"outside\": {}", text::quote(&key.structure)));
    }
    if let Some(layered) = layered {
        let entries = layered.legend.iter().map(|(c, d)| (*c, layers::entry(d)));
        parts.push(text::legend(
            "furniture_legend",
            &entries.collect::<Vec<_>>(),
            "  ",
        ));
    }
    parts
}

/// The lines between the legends and the decks: the wiring legend, what
/// the player wears and the intro, those the map has.
fn tail(map: &LoadedMap, wiring: &[(char, String)]) -> Result<Vec<String>, WriteError> {
    let mut parts = Vec::new();
    if !wiring.is_empty() {
        let entries: Vec<_> = wiring.iter().map(|(c, k)| (*c, text::quote(k))).collect();
        parts.push(text::legend("wiring_legend", &entries, "  "));
    }
    let worn = items::list(&map.worn, &map.content)?;
    if !worn.is_empty() {
        parts.push(format!("  \"player_wears\": {}", text::specs(&worn)));
    }
    if !map.intro.is_empty() {
        parts.push(text::lines("intro", &map.intro, "  "));
    }
    Ok(parts)
}

/// A position's coordinate as an index. Positions on a map are never
/// negative.
fn index(n: i32) -> usize {
    usize::try_from(n).expect("a position on the map")
}

/// Whether the map's furniture can't be drawn in `rows` alone (see
/// [`pieces_drawable`]).
fn needs_layers(map: &LoadedMap) -> bool {
    draw(map, true).is_ok_and(|flat| !pieces_drawable(map, &flat.tiles))
}

/// Where each row of deck `z` has ship (anything but `outside`, its
/// cable, or where the player starts): from its first such column to just
/// after its last, or `None` if it's all outside.
fn row_ends(
    drawing: &Drawing,
    z: usize,
    outside: &Key,
    start: (usize, usize, usize),
) -> Vec<Option<(usize, usize)>> {
    let (tiles, cables) = (&drawing.tiles[z], &drawing.cables[z]);
    let ship = |x: usize, y: usize| {
        tiles[y][x] != *outside || cables[y][x].is_some() || (x, y, z) == start
    };
    let ends = |y: usize| {
        let first = (0..tiles[y].len()).find(|&x| ship(x, y))?;
        let last = (0..tiles[y].len()).rev().find(|&x| ship(x, y))?;
        Some((first, last + 1))
    };
    (0..tiles.len()).map(ends).collect()
}

/// Cuts the `outside` tiles from around each deck's drawing, as a map
/// file with `outside` can leave them out: the rows run from the first
/// to the last that has any of the ship, from the leftmost column with
/// any, and each stops at its last tile of ship. A deck all outside
/// keeps one empty row. Where each deck now starts goes in `origins`.
fn crop(drawing: &mut Drawing, outside: Option<&Key>, start: Pos) {
    let depth = drawing.tiles.len();
    drawing.origins = vec![(0, 0); depth];
    let Some(outside) = outside else {
        return;
    };
    let start = (index(start.x), index(start.y), index(start.z));
    for z in 0..depth {
        let ends = row_ends(drawing, z, outside, start);
        let rows: Vec<usize> = (0..ends.len()).filter(|&y| ends[y].is_some()).collect();
        let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
            drawing.tiles[z] = vec![Vec::new()];
            drawing.cables[z] = vec![Vec::new()];
            continue;
        };
        let left = ends.iter().flatten().map(|e| e.0).min().unwrap_or(0);
        let cut = |y: usize| left..ends[y].map_or(left, |e| e.1);
        drawing.tiles[z] = (top..=bottom)
            .map(|y| drawing.tiles[z][y][cut(y)].to_vec())
            .collect();
        drawing.cables[z] = (top..=bottom)
            .map(|y| drawing.cables[z][y][cut(y)].to_vec())
            .collect();
        drawing.origins[z] = (left, top);
    }
}

/// Each tile's key and cable. With `things`, keys say what stands and
/// lies on each tile too; without, only what each tile is.
fn draw(map: &LoadedMap, things: bool) -> Result<Drawing, WriteError> {
    let (content, tiles) = (&map.content, &map.map);
    let mut floor: HashMap<Pos, Vec<crate::item::Item>> = HashMap::new();
    for f in &map.floor_items {
        floor.entry(f.at).or_default().push(f.item.clone());
    }
    let mut drawing = Drawing {
        tiles: Vec::new(),
        cables: Vec::new(),
        origins: Vec::new(),
    };
    for z in 0..tiles.depth() {
        let mut deck = Vec::new();
        let mut cables = Vec::new();
        for y in 0..tiles.height() {
            let row = (0..tiles.width()).map(|x| Pos::new(x, y, z));
            let keys = row
                .clone()
                .map(|p| tile_key(map, p, floor.get(&p).filter(|_| things)));
            deck.push(keys.collect::<Result<Vec<_>, _>>()?);
            let cable = |p| {
                tiles
                    .cable_at(p)
                    .map(|c| content.cables()[usize::from(c)].id.clone())
            };
            cables.push(row.map(cable).collect());
        }
        drawing.tiles.push(deck);
        drawing.cables.push(cables);
    }
    if things {
        furnish(map, &mut drawing.tiles)?;
    }
    Ok(drawing)
}

/// Whether every tile under each piece of furniture is drawn alike. One
/// character says everything about a tile, and a piece is the run of
/// tiles drawn with its character, so a locker two tiles wide standing on
/// two different floors (or with a scrap beside it on one tile) can't be
/// drawn in `rows`: the loader would cut it in two. Layers can.
fn pieces_drawable(map: &LoadedMap, tiles: &[Vec<Vec<Key>>]) -> bool {
    let at = |p: Pos| &tiles[index(p.z)][index(p.y)][index(p.x)];
    map.furniture.iter().all(|piece| {
        let kind = &map.content.furniture()[usize::from(piece.kind)];
        piece.tiles(kind).all(|p| at(p) == at(piece.at))
    })
}

/// What the legend says about the tile at `p`, before furniture.
fn tile_key(
    map: &LoadedMap,
    p: Pos,
    floor: Option<&Vec<crate::item::Item>>,
) -> Result<Key, WriteError> {
    let content = &map.content;
    let structure = &content.structures()[usize::from(map.map.structure_index(p).unwrap_or(0))];
    let material = &content.materials()[usize::from(map.map.material_index(p).unwrap_or(0))];
    let mut key = Key::plain(&structure.id);
    key.material = (material.id != structure.material).then(|| material.id.clone());
    key.items = items::list(floor.map_or(&[][..], Vec::as_slice), content)?;
    Ok(key)
}

/// Stands each piece of furniture on every tile it covers.
fn furnish(map: &LoadedMap, tiles: &mut [Vec<Vec<Key>>]) -> Result<(), WriteError> {
    let content = &map.content;
    for piece in &map.furniture {
        let kind = &content.furniture()[usize::from(piece.kind)];
        own_material(map, piece)?;
        let contents = items::list(&piece.contents, content)?;
        for p in piece.tiles(kind) {
            let tile = &mut tiles[index(p.z)][index(p.y)][index(p.x)];
            tile.furniture = Some(kind.id.clone());
            tile.turned = piece.turned;
            tile.contents.clone_from(&contents);
        }
    }
    Ok(())
}

/// `Ok` if `piece` is made of its kind's own material, the only one a
/// map can give furniture.
fn own_material(map: &LoadedMap, piece: &crate::furniture::Piece) -> Result<(), WriteError> {
    let kind = &map.content.furniture()[usize::from(piece.kind)];
    match map.content.materials()[usize::from(piece.material)].id == kind.material {
        true => Ok(()),
        false => Err(WriteError::Undrawable(format!(
            "a {} of another material than its own",
            kind.id
        ))),
    }
}

/// Each deck's keys, in the order they first appear, leaving out the
/// player's tile (drawn `@`) unless another tile is the same.
fn used_keys(drawing: &Drawing, start: Pos) -> Vec<Vec<Key>> {
    let start = (index(start.x), index(start.y), index(start.z));
    let mut decks = Vec::new();
    for (z, deck) in drawing.tiles.iter().enumerate() {
        let mut known: HashSet<&Key> = HashSet::new();
        let (ox, oy) = drawing.origins[z];
        let keys = deck.iter().enumerate().flat_map(|(y, row)| {
            let at = move |(x, key)| ((x + ox, y + oy, z), key);
            row.iter().enumerate().map(at)
        });
        let new = keys.filter(|&(at, key)| at != start && known.insert(key));
        decks.push(new.map(|(_, key)| key.clone()).collect());
    }
    decks
}

/// The wiring legend: `like`'s entries, then one for each other kind of
/// cable the map has, using a character no entry uses yet.
fn wiring_legend(drawing: &Drawing, like: &Like) -> Vec<(char, String)> {
    let mut legend = like.wiring();
    let kinds = drawing.cables.iter().flatten().flatten().flatten();
    for kind in kinds {
        if legend.iter().all(|(_, k)| k != kind) {
            let free = legend::pool().find(|c| legend.iter().all(|(t, _)| t != c));
            legend.push((free.expect("hundreds of characters"), kind.clone()));
        }
    }
    legend
}

/// One deck's object in the `decks` list.
fn deck_text(
    map: &LoadedMap,
    z: usize,
    (drawing, layers): (&Drawing, Option<&layers::DeckLayers>),
    legends: &Legends,
    wiring: &[(char, String)],
) -> String {
    let indent = "      ";
    let mut parts = vec![format!(
        "{indent}\"name\": {}",
        text::quote(&map.deck_names[z])
    )];
    parts.extend(
        map.deck_air
            .get(z)
            .map_or_else(Vec::new, |a| air_lines(a, indent)),
    );
    if !legends.decks[z].is_empty() {
        let own = text::key_legend(&legends.decks[z]);
        parts.push(text::legend("legend", &own, indent));
    }
    let (ox, oy) = drawing.origins[z];
    if (ox, oy) != (0, 0) {
        parts.push(format!("{indent}\"origin\": [{ox}, {oy}]"));
    }
    let start = map.player_start;
    let start = (index(start.x), index(start.y), index(start.z));
    let glyphs = &legends.glyphs[z];
    let rows: Vec<String> = drawing.tiles[z]
        .iter()
        .enumerate()
        .map(|(y, row)| {
            let glyph = |(x, key)| match (x + ox, y + oy, z) == start {
                true => PLAYER_START,
                false => glyphs[key],
            };
            row.iter().enumerate().map(glyph).collect()
        })
        .collect();
    parts.push(text::lines("rows", &rows, indent));
    let cables = wiring_rows(&drawing.cables[z], wiring);
    if !cables.is_empty() {
        parts.push(text::lines("wiring", &cables, indent));
    }
    parts.extend(layers.map_or_else(Vec::new, |l| layer_lines(l, indent)));
    format!("    {{\n{}\n    }}", parts.join(",\n"))
}

/// A deck's `furniture`, `stock` and `items`, those it has.
fn layer_lines(layers: &layers::DeckLayers, indent: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if !layers.furniture.is_empty() {
        lines.push(text::lines("furniture", &layers.furniture, indent));
    }
    if !layers.stock.is_empty() {
        lines.push(text::objects("stock", &layers.stock, indent));
    }
    if !layers.items.is_empty() {
        lines.push(text::objects("items", &layers.items, indent));
    }
    lines
}

/// A deck's `pressure` and `temperature` lines, left out at their
/// defaults (100% and 20 °C).
fn air_lines(air: &DeckAir, indent: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if air.pressure_percent != 100 {
        lines.push(format!("{indent}\"pressure\": {}", air.pressure_percent));
    }
    if air.celsius != super::DEFAULT_CELSIUS {
        lines.push(format!("{indent}\"temperature\": {}", air.celsius));
    }
    lines
}

/// A deck's wiring rows: spaces where there's no cable, with trailing
/// spaces and empty rows at the end left off.
fn wiring_rows(cables: &[Vec<Option<String>>], wiring: &[(char, String)]) -> Vec<String> {
    let glyph: HashMap<&str, char> = wiring.iter().map(|(c, k)| (k.as_str(), *c)).collect();
    let mut rows: Vec<String> = cables
        .iter()
        .map(|row| {
            let drawn: String = row
                .iter()
                .map(|c| c.as_deref().map_or(' ', |k| glyph[k]))
                .collect();
            drawn.trim_end().to_string()
        })
        .collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;

    /// A two-deck test map using most of what a map file can say. The
    /// `json!` macro builds it, since its rows are full of `#`, which
    /// can't go in a raw string (see AGENTS.md).
    fn busy_json() -> String {
        let floor = |extra: serde_json::Value| {
            let mut entry = serde_json::json!({ "structure": "floor" });
            entry
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            entry
        };
        let legend = serde_json::json!({
            "#": "wall", ".": "floor",
            "+": { "structure": "door", "material": "hard_alloy" },
            "*": floor(serde_json::json!({ "items": [
                { "item": "scrap", "material": "hard_alloy", "count": 3 }, { "item": "scrap" } ] })),
            "c": floor(serde_json::json!({ "furniture": "cabinet", "contents": [
                { "item": "cell", "charge_percent": 50 }, { "item": "torch", "charge_percent": 30 } ] })),
            "h": floor(serde_json::json!({ "furniture": "cabinet", "contents": [
                { "item": "hood", "charge_percent": 100 }, { "item": "canister", "charge_percent": 40 } ] })),
            "B": floor(serde_json::json!({ "furniture": "bench", "turned": true })),
            "x": floor(serde_json::json!({ "furniture": "crate" })),
        });
        let map = serde_json::json!({
            "id": "busy", "name": "Busy", "legend": legend,
            "wiring_legend": { "=": "cable", "%": "burnt" },
            "player_wears": [ { "item": "suit" } ], "intro": [ "Hello." ],
            "decks": [
                { "name": "Low", "pressure": 50, "temperature": -5,
                  "rows": [ "#######", "#@*.cB#", "#.x.hB#", "###+###" ],
                  "wiring": [ "", " ==%" ] },
                { "legend": { "x": "wall" },
                  "rows": [ "xxxxxxx", "x.....x", "x.....x", "xxxxxxx" ] },
            ],
        });
        map.to_string()
    }

    fn busy() -> LoadedMap {
        parse_map(&busy_json()).unwrap()
    }

    /// The map `write_map` gives, loaded again.
    fn again(map: &LoadedMap, like: Option<&str>) -> LoadedMap {
        let text = write_map(map, like).unwrap();
        parse_map(&text).unwrap_or_else(|e| panic!("{e}\n{text}"))
    }

    #[test]
    fn a_written_map_loads_as_the_same_map() {
        let map = busy();
        assert_eq!(again(&map, None), map);
        assert_eq!(again(&map, Some(&busy_json())), map);
    }

    #[test]
    fn written_like_its_text_a_map_keeps_its_characters_and_deck_legends() {
        let text = write_map(&busy(), Some(&busy_json())).unwrap();
        assert!(text.contains("\"#######\",\n        \"#@*.cB#\""), "{text}");
        assert!(
            text.contains("\"legend\": {\n        \"x\": \"wall\""),
            "{text}"
        );
        assert!(text.contains("\"=\": \"cable\""), "{text}");
    }

    #[test]
    fn defaults_are_left_out_and_the_rest_is_said() {
        let text = write_map(&busy(), None).unwrap();
        assert!(text.contains("\"pressure\": 50"), "{text}");
        assert!(text.contains("\"temperature\": -5"), "{text}");
        assert!(text.contains("\"name\": \"Deck 1\""), "{text}");
        assert_eq!(text.matches("pressure").count(), 1, "deck 1 is at 100%");
        assert!(text.contains("\"turned\": true"));
        assert!(text.contains("\"player_wears\": [ { \"item\": \"suit\" } ]"));
        assert!(text.contains("\"intro\": [\n    \"Hello.\"\n  ]"));
    }

    #[test]
    fn a_new_kind_of_tile_gets_a_character_no_legend_uses() {
        let mut map = busy();
        let at = Pos::new(3, 1, 1);
        map.map.set_material(at, 1);
        let text = write_map(&map, Some(&busy_json())).unwrap();
        assert_eq!(again(&map, Some(&busy_json())), map);
        // The floor's own glyph is '.', taken, so the pool's first free one.
        assert!(
            text.contains("\"a\": { \"structure\": \"floor\", \"material\": \"hard_alloy\" }"),
            "{text}"
        );
    }

    #[test]
    fn a_shared_character_another_deck_has_taken_moves_to_a_new_one() {
        // Deck 1's own legend says x is a wall; drawing a crate there too
        // needs another character, since the shared x (a crate) is taken.
        let mut map = busy();
        map.furniture.push(crate::furniture::Piece {
            at: Pos::new(1, 1, 1),
            ..map.furniture[0].clone()
        });
        assert_eq!(again(&map, Some(&busy_json())), map);
    }

    #[test]
    fn a_map_with_no_cable_or_wearing_or_intro_says_nothing_of_them() {
        let json = serde_json::json!({ "id": "a", "name": "A", "legend": { "#": "wall" },
            "decks": [ { "rows": [ "###", "#@#", "###" ] } ] });
        let map = parse_map(&json.to_string()).unwrap();
        let text = write_map(&map, None).unwrap();
        for absent in ["wiring", "player_wears", "intro", "pressure", "temperature"] {
            assert!(!text.contains(absent), "{absent}: {text}");
        }
        assert_eq!(again(&map, None), map);
    }

    #[test]
    fn a_new_kind_of_cable_gets_its_own_character() {
        let mut map = busy();
        map.map.set_cable(Pos::new(1, 1, 1), Some(2));
        let text = write_map(&map, Some(&busy_json())).unwrap();
        assert_eq!(again(&map, Some(&busy_json())), map);
        assert!(text.contains("\"a\": \"switch_on\""), "{text}");
    }

    #[test]
    fn odd_entries_in_the_older_text_are_passed_over() {
        let like = serde_json::json!({ "legend": { "ab": "wall", "@": "floor", "?": "nothing",
            "!": { "structure": "floor", "items": [ { "item": "nothing" } ] },
            "~": { "structure": "floor", "items": [ { "item": "scrap", "count": -1 } ] },
            "^": 5 },
            "wiring_legend": { "=": 5, "xy": "cable" }, "decks": [ {}, {}, {} ] });
        assert_eq!(again(&busy(), Some(&like.to_string())), busy());
    }

    #[test]
    fn older_text_that_is_not_a_map_is_an_error() {
        for like in ["not json", "{ \"legend\": [] }"] {
            let error = write_map(&busy(), Some(like)).unwrap_err();
            assert!(matches!(error, WriteError::Like(_)), "{like}");
            assert!(
                error
                    .to_string()
                    .starts_with("the older map text isn't a map")
            );
        }
    }

    /// The error from writing `busy()` changed by `change`.
    fn undrawable(change: impl FnOnce(&mut LoadedMap)) -> String {
        let mut map = busy();
        change(&mut map);
        let error = write_map(&map, None).unwrap_err();
        assert!(matches!(error, WriteError::Undrawable(_)), "{error:?}");
        error.to_string()
    }

    /// A change made to a test map, boxed so a list can hold different ones.
    type Change = Box<dyn FnOnce(&mut LoadedMap)>;

    /// The first cabinet's contents (a cell, then a torch).
    fn cabinet(m: &mut LoadedMap) -> &mut Vec<crate::item::Item> {
        let i = m
            .furniture
            .iter()
            .position(|p| !p.contents.is_empty())
            .unwrap();
        &mut m.furniture[i].contents
    }

    #[test]
    fn what_a_map_cannot_say_is_an_error() {
        let cases: Vec<(&str, Change)> = vec![
            (
                "another material",
                Box::new(|m| m.furniture[0].material = 1),
            ),
            (
                "things inside a suit",
                Box::new(|m| {
                    let scrap = m.floor_items[0].item.clone();
                    m.worn[0].pockets[0].push(scrap);
                }),
            ),
            ("a switched-on torch", Box::new(|m| cabinet(m)[1].on = true)),
            (
                "the charge of this cell",
                Box::new(|m| cabinet(m)[0].charge_j = 1),
            ),
            (
                "the charge of this torch",
                Box::new(|m| {
                    let torch = &mut cabinet(m)[1];
                    torch.cell.as_mut().unwrap().material = 1;
                }),
            ),
            (
                "the charge of this torch",
                Box::new(|m| {
                    let torch = &mut cabinet(m)[1];
                    torch.cell.as_mut().unwrap().kind = torch.kind;
                }),
            ),
            (
                "the charge of this scrap",
                Box::new(|m| {
                    let cell = Box::new(m.floor_items[0].item.clone());
                    m.floor_items[0].item.cell = Some(cell);
                }),
            ),
        ];
        for (says, change) in cases {
            let error = undrawable(change);
            assert!(error.starts_with("a map file can't say this"), "{error}");
            assert!(error.contains(says), "{says}: {error}");
        }
    }

    #[test]
    fn a_map_written_in_layers_loads_the_same_and_writes_the_same_again() {
        let map = busy();
        let layered = write_layered_map(&map, Some(&busy_json())).unwrap();
        for part in [
            "\"furniture_legend\"",
            "\"furniture\"",
            "\"stock\"",
            "\"items\"",
        ] {
            assert!(layered.contains(part), "{part}: {layered}");
        }
        assert_eq!(parse_map(&layered).unwrap(), map);
        assert_eq!(write_map(&map, Some(&layered)).unwrap(), layered);
        assert_eq!(again(&map, None), map);
    }

    #[test]
    fn furniture_on_mixed_floor_is_written_in_layers() {
        let mut map = busy();
        map.map.set_material(Pos::new(5, 1, 0), 1);
        let text = write_map(&map, Some(&busy_json())).unwrap();
        assert!(text.contains("\"furniture_legend\""), "{text}");
        assert_eq!(parse_map(&text).unwrap(), map);
    }

    #[test]
    fn odd_furniture_legend_entries_in_the_older_text_are_passed_over() {
        let like = serde_json::json!({ "furniture_legend": {
            "ab": "crate", " ": "crate", "?": "sofa", "!": 5, "x": "crate", "y": "crate" } });
        let text = write_layered_map(&busy(), Some(&like.to_string())).unwrap();
        assert!(text.contains("\"x\": \"crate\""), "{text}");
        assert!(!text.contains("\"y\""), "one character per kind: {text}");
        assert_eq!(parse_map(&text).unwrap(), busy());
    }

    #[test]
    fn furniture_of_another_material_cannot_be_written_in_layers_either() {
        let mut map = busy();
        map.furniture[0].material = 1;
        let error = write_layered_map(&map, None).unwrap_err();
        assert!(error.to_string().contains("another material"), "{error}");
    }
}
