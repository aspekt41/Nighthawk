//! Writing a map back out as map-file text, straight from the map in
//! memory, in ids alone (see the `ids` module): the other half of
//! [`super::parse_map`].
//!
//! A level editor changes a [`LoadedMap`] and saves it with
//! [`write_map`]. The promise, tested on every shipped map and after
//! hundreds of random edits, is that `parse_map(write_map(map))` gives
//! back exactly `map`. Everything is written in a fixed order (row by row,
//! then furniture and items in reading order), so saving a map that
//! changed in one place changes the text in about one place too.

mod items;
mod text;

use std::fmt;

use super::{DeckAir, LoadedMap};
use crate::item::Item;
use crate::pos::Pos;

/// Why a map can't be written.
#[derive(Debug)]
pub enum WriteError {
    /// Something a map file has no way to say, like a locker made of
    /// another material or a lamp switched on.
    Undrawable(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let WriteError::Undrawable(why) = self;
        write!(f, "a map file can't say this: {why}")
    }
}

impl std::error::Error for WriteError {}

/// A tile as the file says it: its structure's and material's numbers.
type Made = (u16, u16);

/// The part of a deck a file writes, when the map has an `outside`: from
/// `(left, top)`, each row as long as `widths` says.
struct Frame {
    left: usize,
    top: usize,
    widths: Vec<usize>,
}

/// The text of a map file that loads as `map`.
pub fn write_map(map: &LoadedMap) -> Result<String, WriteError> {
    let outside = outside(map);
    let frames: Vec<Frame> = (0..map.map.depth())
        .map(|z| frame(map, z, outside))
        .collect();
    let start = map.player_start;
    let frame = &frames[index(start.z)];
    let (x, y) = (index(start.x) - frame.left, index(start.y) - frame.top);
    let mut parts = vec![
        "  \"$schema\": \"../schema/map.schema.json\"".to_string(),
        format!("  \"id\": {}", text::quote(&map.id)),
        format!("  \"name\": {}", text::quote(&map.name)),
        format!("  \"start\": [{x}, {y}, {}]", start.z),
    ];
    if let Some((s, _)) = outside {
        let id = &map.content.structures()[usize::from(s)].id;
        parts.push(format!("  \"outside\": {}", text::quote(id)));
    }
    let worn = items::list(&map.worn, &map.content)?;
    if !worn.is_empty() {
        parts.push(format!("  \"player_wears\": {}", text::specs(&worn)));
    }
    if !map.intro.is_empty() {
        parts.push(text::lines("intro", &map.intro, "  "));
    }
    let decks = frames.iter().enumerate().map(|(z, f)| deck(map, z, f));
    let decks = decks.collect::<Result<Vec<_>, _>>()?;
    parts.push(format!("  \"decks\": [\n{}\n  ]", decks.join(",\n")));
    Ok(format!("{{\n{}\n}}\n", parts.join(",\n")))
}

/// A position's coordinate as an index. Positions on a map are never
/// negative.
fn index(n: i32) -> usize {
    usize::try_from(n).expect("a position on the map")
}

/// What the tile at `p` is made of.
fn made(map: &LoadedMap, p: Pos) -> Made {
    let structure = map.map.structure_index(p).unwrap_or(0);
    (structure, map.map.material_index(p).unwrap_or(0))
}

/// The map's `outside`: the first tile of deep space found, if it's of
/// its own material (as a file's `outside` fills). A map with none is
/// written whole.
fn outside(map: &LoadedMap) -> Option<Made> {
    let content = &map.content;
    let p = map
        .map
        .positions()
        .find(|&p| map.map.get(p).is_some_and(|t| t.outside))?;
    let (s, m) = made(map, p);
    let own = &content.structures()[usize::from(s)].material;
    (content.materials()[usize::from(m)].id == *own).then_some((s, m))
}

/// The part of deck `z` to write: without an `outside`, all of it; with
/// one, from the first row and column that has any of the ship to each
/// row's last tile of ship (tiles of `outside` with no cable, which the
/// loader fills back in). A deck all outside is one empty row.
fn frame(map: &LoadedMap, z: i32, outside: Option<Made>) -> Frame {
    let (w, h) = (index(map.map.width()), index(map.map.height()));
    let Some(outside) = outside else {
        return Frame {
            left: 0,
            top: 0,
            widths: vec![w; h],
        };
    };
    let ship = |x: usize, y: usize| {
        let p = Pos::new(super::to_i32(x), super::to_i32(y), z);
        made(map, p) != outside || map.map.cable_at(p).is_some() || p == map.player_start
    };
    let ends: Vec<Option<(usize, usize)>> = (0..h)
        .map(|y| {
            let first = (0..w).find(|&x| ship(x, y))?;
            let last = (0..w).rev().find(|&x| ship(x, y))?;
            Some((first, last + 1))
        })
        .collect();
    let rows: Vec<usize> = (0..h).filter(|&y| ends[y].is_some()).collect();
    let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
        return Frame {
            left: 0,
            top: 0,
            widths: vec![0],
        };
    };
    let left = ends.iter().flatten().map(|e| e.0).min().unwrap_or(0);
    let widths = (top..=bottom)
        .map(|y| ends[y].map_or(0, |e| e.1 - left))
        .collect();
    Frame { left, top, widths }
}

/// One deck's object in the `decks` list.
fn deck(map: &LoadedMap, z: usize, frame: &Frame) -> Result<String, WriteError> {
    let indent = "      ";
    let mut parts = vec![format!(
        "{indent}\"name\": {}",
        text::quote(&map.deck_names[z])
    )];
    parts.extend(
        map.deck_air
            .get(z)
            .map_or_else(Vec::new, |a| air(a, indent)),
    );
    if (frame.left, frame.top) != (0, 0) {
        parts.push(format!(
            "{indent}\"origin\": [{}, {}]",
            frame.left, frame.top
        ));
    }
    let at = |x: usize, y: usize| {
        let (x, y) = (super::to_i32(frame.left + x), super::to_i32(frame.top + y));
        Pos::new(x, y, super::to_i32(z))
    };
    let tiles = frame.widths.iter().enumerate().map(|(y, &w)| {
        let row = (0..w).map(|x| made(map, at(x, y)));
        tile_runs(map, row)
    });
    parts.push(text::objects("tiles", &tiles.collect::<Vec<_>>(), indent));
    let cable = cable_rows(map, frame, at);
    if !cable.is_empty() {
        parts.push(text::objects("cable", &cable, indent));
    }
    parts.extend(things(map, z, frame, indent)?);
    Ok(format!("    {{\n{}\n    }}", parts.join(",\n")))
}

/// A deck's `pressure` and `temperature` lines, left out at their
/// defaults (100% and 20 °C).
fn air(air: &DeckAir, indent: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if air.pressure_percent != 100 {
        lines.push(format!("{indent}\"pressure\": {}", air.pressure_percent));
    }
    if air.celsius != super::DEFAULT_CELSIUS {
        lines.push(format!("{indent}\"temperature\": {}", air.celsius));
    }
    lines
}

/// Runs of the same thing in a row: `(thing, how many)`, in order.
fn runs<T: PartialEq>(row: impl Iterator<Item = T>) -> Vec<(T, usize)> {
    let mut runs: Vec<(T, usize)> = Vec::new();
    for thing in row {
        match runs.last_mut() {
            Some((last, n)) if *last == thing => *n += 1,
            _ => runs.push((thing, 1)),
        }
    }
    runs
}

/// A row of tiles as runs: `[["bulkhead", 3], ["deck_plating", 2, "bone"]]`.
fn tile_runs(map: &LoadedMap, row: impl Iterator<Item = Made>) -> String {
    let content = &map.content;
    let run = |((s, m), n): (Made, usize)| {
        let structure = &content.structures()[usize::from(s)];
        let material = &content.materials()[usize::from(m)].id;
        match *material == structure.material {
            true => format!("[{}, {n}]", text::quote(&structure.id)),
            false => format!(
                "[{}, {n}, {}]",
                text::quote(&structure.id),
                text::quote(material)
            ),
        }
    };
    let runs: Vec<String> = runs(row).into_iter().map(run).collect();
    format!("[{}]", runs.join(", "))
}

/// A deck's cable, row by row, as runs with `null` for none: each row
/// stops at its last cable, and the rows stop at the last with any.
fn cable_rows(map: &LoadedMap, frame: &Frame, at: impl Fn(usize, usize) -> Pos) -> Vec<String> {
    let content = &map.content;
    let mut rows: Vec<String> = frame
        .widths
        .iter()
        .enumerate()
        .map(|(y, &w)| {
            let cable = |x| map.map.cable_at(at(x, y));
            let mut row = runs((0..w).map(cable));
            if row.last().is_some_and(|(c, _)| c.is_none()) {
                row.pop();
            }
            let id = |c: Option<u16>| {
                c.map_or("null".into(), |c| {
                    text::quote(&content.cables()[usize::from(c)].id)
                })
            };
            let row: Vec<String> = row
                .into_iter()
                .map(|(c, n)| format!("[{}, {n}]", id(c)))
                .collect();
            format!("[{}]", row.join(", "))
        })
        .collect();
    while rows.last().is_some_and(|r| r == "[]") {
        rows.pop();
    }
    rows
}

/// A deck's `furniture` and `items` lists, those it has, with positions
/// counted from the deck's frame.
fn things(
    map: &LoadedMap,
    z: usize,
    frame: &Frame,
    indent: &str,
) -> Result<Vec<String>, WriteError> {
    let on_deck = |p: &Pos| index(p.z) == z;
    let local = |p: Pos| (index(p.x) - frame.left, index(p.y) - frame.top);
    let mut furniture = Vec::new();
    for piece in map.furniture.iter().filter(|p| on_deck(&p.at)) {
        furniture.push(piece_line(map, piece, local(piece.at))?);
    }
    let mut lying: Vec<(Pos, Vec<Item>)> = Vec::new();
    for f in map.floor_items.iter().filter(|f| on_deck(&f.at)) {
        match lying.last_mut() {
            Some((at, list)) if *at == f.at => list.push(f.item.clone()),
            _ => lying.push((f.at, vec![f.item.clone()])),
        }
    }
    let mut items = Vec::new();
    for (at, list) in lying {
        let (x, y) = local(at);
        let specs = text::specs(&items::list(&list, &map.content)?);
        items.push(format!("{{ \"at\": [{x}, {y}], \"items\": {specs} }}"));
    }
    let mut parts = Vec::new();
    if !furniture.is_empty() {
        parts.push(text::objects("furniture", &furniture, indent));
    }
    if !items.is_empty() {
        parts.push(text::objects("items", &items, indent));
    }
    Ok(parts)
}

/// One piece of furniture: `{ "at": [x, y], "furniture": "locker", ... }`.
/// A map gives furniture its kind's own material, so another can't be
/// written.
fn piece_line(
    map: &LoadedMap,
    piece: &crate::furniture::Piece,
    (x, y): (usize, usize),
) -> Result<String, WriteError> {
    let content = &map.content;
    let kind = &content.furniture()[usize::from(piece.kind)];
    if content.materials()[usize::from(piece.material)].id != kind.material {
        let why = format!("a {} of another material than its own", kind.id);
        return Err(WriteError::Undrawable(why));
    }
    let mut line = format!(
        "{{ \"at\": [{x}, {y}], \"furniture\": {}",
        text::quote(&kind.id)
    );
    if piece.turned {
        line.push_str(", \"turned\": true");
    }
    if !piece.contents.is_empty() {
        let contents = items::list(&piece.contents, content)?;
        line.push_str(&format!(", \"contents\": {}", text::specs(&contents)));
    }
    line.push_str(" }");
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use serde_json::json;

    /// A 5 × 3 room using most of what a map can say: a material, cable
    /// with a gap, a turned bench, a stocked cabinet, items, thin air and
    /// a suit to wear.
    fn busy() -> LoadedMap {
        let map = json!({
            "id": "busy", "name": "Busy", "start": [1, 1, 0],
            "player_wears": [{ "item": "suit" }], "intro": ["Hello."],
            "decks": [ {
                "name": "Low", "pressure": 50, "temperature": -5,
                "tiles": [
                    [["wall", 5]],
                    [["wall", 1], ["floor", 2], ["floor", 1, "hard_alloy"], ["wall", 1]],
                    [["wall", 1], ["floor", 3], ["wall", 1]],
                    [["wall", 5]],
                ],
                "cable": [[], [["cable", 1], [null, 1], ["burnt", 1]]],
                "furniture": [
                    { "at": [3, 1], "furniture": "bench", "turned": true },
                    { "at": [2, 2], "furniture": "cabinet", "contents": [
                        { "item": "cell", "charge_percent": 50 },
                        { "item": "torch", "charge_percent": 30 },
                        { "item": "hood", "charge_percent": 100 } ] },
                ],
                "items": [{ "at": [1, 2], "items": [{ "item": "scrap", "count": 3 }] }],
            } ],
        });
        parse_map(&map.to_string()).unwrap()
    }

    #[test]
    fn a_written_map_loads_as_the_same_map_and_writes_the_same_again() {
        let map = busy();
        let text = write_map(&map).unwrap();
        let again = parse_map(&text).unwrap();
        assert_eq!(again, map);
        assert_eq!(write_map(&again).unwrap(), text);
    }

    #[test]
    fn what_is_written_says_only_what_differs_from_the_defaults() {
        let text = write_map(&busy()).unwrap();
        let says = [
            "\"start\": [1, 1, 0]",
            "[\"floor\", 1, \"hard_alloy\"]",
            "[[\"cable\", 1], [null, 1], [\"burnt\", 1]]",
            "\"furniture\": \"bench\", \"turned\": true",
            "{ \"item\": \"cell\", \"charge_percent\": 50 }",
            "{ \"item\": \"hood\", \"charge_percent\": 100 }",
            "\"items\": [ { \"item\": \"scrap\", \"count\": 3 } ]",
            "\"pressure\": 50",
            "\"temperature\": -5",
            "\"player_wears\": [ { \"item\": \"suit\" } ]",
        ];
        for part in says {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(
            !text.contains("outside") && !text.contains("origin"),
            "{text}"
        );
    }

    #[test]
    fn a_plain_map_says_nothing_it_needn_t() {
        let map = json!({ "id": "a", "name": "A", "start": [0, 0, 0],
            "decks": [{ "tiles": [[["floor", 1]]] }] });
        let map = parse_map(&map.to_string()).unwrap();
        let text = write_map(&map).unwrap();
        for absent in [
            "cable",
            "furniture",
            "items",
            "player_wears",
            "intro",
            "pressure",
        ] {
            assert!(!text.contains(absent), "{absent}: {text}");
        }
        assert_eq!(parse_map(&text).unwrap(), map);
    }

    /// The first cabinet's contents (a cell, a torch, a hood).
    fn cabinet(m: &mut LoadedMap) -> &mut Vec<Item> {
        let i = m
            .furniture
            .iter()
            .position(|p| !p.contents.is_empty())
            .unwrap();
        &mut m.furniture[i].contents
    }

    /// A change made to a test map, boxed so a list can hold different ones.
    type Change = Box<dyn FnOnce(&mut LoadedMap)>;

    #[test]
    fn what_a_map_cannot_say_is_an_error() {
        let cases: Vec<(&str, Change)> = vec![
            (
                "a bench of another material",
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
                    cabinet(m)[1].cell.as_mut().unwrap().material = 1;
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
            let mut map = busy();
            change(&mut map);
            let error = write_map(&map).unwrap_err().to_string();
            assert!(error.starts_with("a map file can't say this"), "{error}");
            assert!(error.contains(says), "{says}: {error}");
        }
    }
}
