//! Writing a map's layers (see [`crate::map_file`]'s `layers` module):
//! the furniture drawn on its own layer, and each piece's stock and each
//! tile's items listed by where they are.

use std::collections::HashMap;

use super::items::{self, Spec};
use super::legend::{Like, pool};
use super::{WriteError, index, text};
use crate::map_file::LoadedMap;
use crate::pos::Pos;

/// A kind of furniture by id, and whether it's turned.
pub type Drawn = (String, bool);

/// The layers of a whole map, written out.
pub struct Layered {
    /// The furniture legend: each character and what it draws.
    pub legend: Vec<(char, Drawn)>,
    pub decks: Vec<DeckLayers>,
}

/// One deck's layers, as the lines of its file.
#[derive(Default)]
pub struct DeckLayers {
    pub furniture: Vec<String>,
    pub stock: Vec<String>,
    pub items: Vec<String>,
}

/// `{ "at": [x, y], "<name>": [ ... ] }`.
fn at_line(at: Pos, name: &str, specs: &[Spec]) -> String {
    format!(
        "{{ \"at\": [{}, {}], \"{name}\": {} }}",
        at.x,
        at.y,
        text::specs(specs)
    )
}

/// Works out every deck's layers, keeping `like`'s furniture characters.
/// Positions are written from each deck's origin (see `crop`).
pub fn layer(
    map: &LoadedMap,
    like: &Like,
    origins: &[(usize, usize)],
) -> Result<Layered, WriteError> {
    let content = &map.content;
    let (w, h) = (index(map.map.width()), index(map.map.height()));
    let depth = index(map.map.depth());
    let mut legend = like.furniture(content);
    let mut grids = vec![vec![vec![' '; w]; h]; depth];
    let mut decks: Vec<DeckLayers> = (0..depth).map(|_| DeckLayers::default()).collect();
    for piece in &map.furniture {
        let kind = &content.furniture()[usize::from(piece.kind)];
        super::own_material(map, piece)?;
        let glyph = glyph_for(&mut legend, (kind.id.clone(), piece.turned), kind.glyph);
        for p in piece.tiles(kind) {
            grids[index(p.z)][index(p.y)][index(p.x)] = glyph;
        }
        if !piece.contents.is_empty() {
            let contents = items::list(&piece.contents, content)?;
            decks[index(piece.at.z)]
                .stock
                .push(at_line(piece.at, "contents", &contents));
        }
    }
    lying(map, &mut decks, origins)?;
    for ((deck, grid), &(ox, oy)) in decks.iter_mut().zip(grids).zip(origins) {
        let moved = grid
            .into_iter()
            .skip(oy)
            .map(|row| row.into_iter().skip(ox).collect());
        deck.furniture = trimmed(moved.collect());
    }
    Ok(Layered { legend, decks })
}

/// Each tile's floor items, as its deck's `items` lines. The items are in
/// reading order, so one tile's are all together.
fn lying(
    map: &LoadedMap,
    decks: &mut [DeckLayers],
    origins: &[(usize, usize)],
) -> Result<(), WriteError> {
    let mut lying: Vec<(Pos, Vec<crate::item::Item>)> = Vec::new();
    for f in &map.floor_items {
        match lying.last_mut() {
            Some((at, list)) if *at == f.at => list.push(f.item.clone()),
            _ => lying.push((f.at, vec![f.item.clone()])),
        }
    }
    for (at, list) in lying {
        let specs = items::list(&list, &map.content)?;
        decks[index(at.z)]
            .items
            .push(at_line(from_origin(at, origins), "items", &specs));
    }
    Ok(())
}

/// `at`, counted from its deck's origin.
fn from_origin(at: Pos, origins: &[(usize, usize)]) -> Pos {
    let (ox, oy) = origins[index(at.z)];
    Pos::new(
        at.x - super::super::to_i32(ox),
        at.y - super::super::to_i32(oy),
        at.z,
    )
}

/// The character `drawn` has in `legend`, adding a new one (its own
/// glyph if free) if it has none yet.
fn glyph_for(legend: &mut Vec<(char, Drawn)>, drawn: Drawn, natural: char) -> char {
    if let Some((c, _)) = legend.iter().find(|(_, d)| *d == drawn) {
        return *c;
    }
    let taken: HashMap<char, ()> = legend.iter().map(|(c, _)| (*c, ())).collect();
    let free = std::iter::once(natural).chain(pool());
    let c = free
        .filter(|c| *c != ' ')
        .find(|c| !taken.contains_key(c))
        .expect("hundreds of characters");
    legend.push((c, drawn));
    c
}

/// A grid's rows as text, with trailing spaces and empty rows at the end
/// left off.
fn trimmed(grid: Vec<Vec<char>>) -> Vec<String> {
    let mut rows: Vec<String> = grid
        .into_iter()
        .map(|row| row.into_iter().collect::<String>().trim_end().to_string())
        .collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    rows
}

/// A furniture legend entry: the id, or `{ "furniture": id, "turned": true }`.
pub fn entry((id, turned): &Drawn) -> String {
    match turned {
        false => text::quote(id),
        true => format!("{{ \"furniture\": {}, \"turned\": true }}", text::quote(id)),
    }
}
