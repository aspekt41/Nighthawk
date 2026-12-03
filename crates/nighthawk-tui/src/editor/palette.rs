//! The editor's palette: everything the content says a map can hold,
//! and what painting each one does.
//!
//! The list comes from the map's own content (structures, materials,
//! furniture, items and kinds of cable), so new content shows up here
//! with no code changes, the same rule the sim keeps (D43).

use nighthawk_sim::{Content, EditError, Item, LoadedMap, Pos};

use crate::skin::TileSet;

/// What painting puts down: one thing from the content, by its number
/// in its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brush {
    /// Makes the tile this structure (a bulkhead, a door, deck plating).
    Structure(u16),
    /// Makes the tile of this material, keeping what it is.
    Material(u16),
    /// Stands a new, empty piece of this furniture with its top-left here.
    Furniture(u16),
    /// Lays one of this item on the floor (or, with `i`, in furniture).
    Item(u16),
    /// Runs this kind of cable through the tile.
    Cable(u16),
}

/// The numbers `0..len` as content numbers. Content lists are far
/// shorter than `u16::MAX`, so none is lost.
fn numbers(len: usize) -> impl Iterator<Item = u16> {
    (0..len).filter_map(|n| u16::try_from(n).ok())
}

/// Every brush the content offers, in the picker's order.
pub fn all(content: &Content) -> Vec<Brush> {
    let structures = numbers(content.structures().len()).map(Brush::Structure);
    let materials = numbers(content.materials().len()).map(Brush::Material);
    let furniture = numbers(content.furniture().len()).map(Brush::Furniture);
    let items = numbers(content.item_types().len()).map(Brush::Item);
    let cables = numbers(content.cables().len()).map(Brush::Cable);
    structures
        .chain(materials)
        .chain(furniture)
        .chain(items)
        .chain(cables)
        .collect()
}

/// What a brush is, in the content's words: its kind, id and name.
struct Facts<'a> {
    kind: &'static str,
    id: &'a str,
    name: &'a str,
}

/// The facts about `brush`. `Brush` numbers come from [`all`], so they're
/// always in their lists.
fn facts(content: &Content, brush: Brush) -> Facts<'_> {
    // Each arm finds the entry and says which of its fields to use.
    match brush {
        Brush::Structure(n) => {
            let s = &content.structures()[usize::from(n)];
            Facts::new("structure", &s.id, &s.name)
        }
        Brush::Material(n) => {
            let m = &content.materials()[usize::from(n)];
            Facts::new("material", &m.id, &m.name)
        }
        Brush::Furniture(n) => {
            let f = &content.furniture()[usize::from(n)];
            Facts::new("furniture", &f.id, &f.name)
        }
        Brush::Item(n) => {
            let i = &content.item_types()[usize::from(n)];
            Facts::new("item", &i.id, &i.name)
        }
        Brush::Cable(n) => {
            let c = &content.cables()[usize::from(n)];
            Facts::new("cable", &c.id, &c.name)
        }
    }
}

impl<'a> Facts<'a> {
    fn new(kind: &'static str, id: &'a str, name: &'a str) -> Self {
        Facts { kind, id, name }
    }
}

/// The glyph `tiles` draws `brush`'s thing with (materials have none of
/// their own: a blank).
fn glyph(content: &Content, tiles: &TileSet, brush: Brush) -> char {
    let id = facts(content, brush).id;
    match brush {
        Brush::Structure(_) => tiles.structure(id).glyph,
        Brush::Material(_) => ' ',
        Brush::Furniture(_) => tiles.furniture(id).glyph,
        Brush::Item(_) => tiles.item(id),
        Brush::Cable(_) => tiles.cable(id),
    }
}

/// The brush's name, like "bulkhead".
pub fn name(content: &Content, brush: Brush) -> String {
    facts(content, brush).name.to_string()
}

/// The brush as the picker and the side panel show it, with its glyph in
/// `tiles`: "structure # bulkhead".
pub fn line(content: &Content, tiles: &TileSet, brush: Brush) -> String {
    let f = facts(content, brush);
    let glyph = glyph(content, tiles, brush);
    format!("{:<9} {glyph} {}", f.kind, f.name)
}

/// The brushes whose kind, id or name contains `filter`, ignoring case,
/// in the picker's order. An empty filter keeps them all.
pub fn filtered(content: &Content, filter: &str) -> Vec<Brush> {
    let filter = filter.to_lowercase();
    let fits = |brush: &Brush| {
        let f = facts(content, *brush);
        [f.kind, f.id, f.name]
            .iter()
            .any(|text| text.to_lowercase().contains(&filter))
    };
    all(content).into_iter().filter(fits).collect()
}

/// A new item of type `kind`, as a map file would make it with no more
/// said: of its own material, and a cell or canister full.
pub fn new_item(content: &Content, kind: u16) -> Item {
    let types = content.item_types();
    let kind_type = &types[usize::from(kind)];
    let material = content.material_index(&kind_type.material).unwrap_or(0);
    let mut item = Item::new(kind, material, types);
    if let Some(cell) = &kind_type.cell {
        item.charge_j = cell.capacity_j();
    }
    if let Some(canister) = &kind_type.canister {
        item.o2_ml = canister.capacity_ml;
    }
    item
}

/// Paints `brush` at `at` on `map`, with the sim's own edit operations,
/// which check what the map loader checks.
pub fn paint(map: &mut LoadedMap, brush: Brush, at: Pos) -> Result<(), EditError> {
    match brush {
        Brush::Structure(n) => map.set_structure(at, n),
        Brush::Material(n) => map.set_material(at, n),
        Brush::Furniture(n) => map.add_furniture(n, at, false),
        Brush::Item(n) => {
            let item = new_item(&map.content, n);
            map.put_item(at, item)
        }
        Brush::Cable(n) => map.set_cable(at, Some(n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load_start_map;

    fn map() -> LoadedMap {
        load_start_map(Some("aft_ring")).unwrap()
    }

    #[test]
    fn the_palette_offers_everything_in_the_content_once() {
        let map = map();
        let c = &map.content;
        let total = c.structures().len()
            + c.materials().len()
            + c.furniture().len()
            + c.item_types().len()
            + c.cables().len();
        let brushes = all(c);
        assert_eq!(brushes.len(), total);
        assert_eq!(brushes[0], Brush::Structure(0));
        assert!(brushes.contains(&Brush::Cable(0)));
    }

    #[test]
    fn the_filter_matches_kind_id_or_name_ignoring_case() {
        let map = map();
        let c = &map.content;
        let lockers = filtered(c, "LOCKER");
        assert!(!lockers.is_empty());
        assert!(
            lockers
                .iter()
                .all(|&b| line(c, &crate::skin::Skin::shipped().tiles, b).contains("locker"))
        );
        // "cable" is a kind, so every cable is listed, along with the
        // items and structures named for cable.
        let cables = filtered(c, "cable");
        assert!(
            cables
                .iter()
                .filter(|b| matches!(b, Brush::Cable(_)))
                .count()
                == c.cables().len()
        );
        assert_eq!(filtered(c, "").len(), all(c).len());
        assert!(filtered(c, "no such thing at all").is_empty());
    }

    #[test]
    fn each_brush_has_a_line_with_its_kind_glyph_and_name() {
        let map = map();
        let c = &map.content;
        let steel = c.material_index("steel").unwrap();
        let locker = c.furniture_index("locker").unwrap();
        assert!(
            line(
                c,
                &crate::skin::Skin::shipped().tiles,
                Brush::Material(steel)
            )
            .starts_with("material")
        );
        assert_eq!(name(c, Brush::Furniture(locker)), "locker");
        let cable = line(c, &crate::skin::Skin::shipped().tiles, Brush::Cable(0));
        assert!(cable.starts_with("cable"), "{cable}");
        let item = line(c, &crate::skin::Skin::shipped().tiles, Brush::Item(0));
        assert!(item.starts_with("item"), "{item}");
    }

    #[test]
    fn new_cells_and_canisters_come_full() {
        let map = map();
        let c = &map.content;
        let kind = |find: fn(&nighthawk_sim::ItemType) -> bool| {
            let n = c.item_types().iter().position(find).unwrap();
            u16::try_from(n).unwrap()
        };
        let cell = new_item(c, kind(|t| t.cell.is_some()));
        assert!(cell.charge_j > 0);
        let canister = new_item(c, kind(|t| t.canister.is_some()));
        assert!(canister.o2_ml > 0);
        let scrap = new_item(c, c.item_type_index("scrap").unwrap());
        assert_eq!((scrap.charge_j, scrap.o2_ml), (0, 0));
    }

    #[test]
    fn painting_uses_the_sims_edits_and_their_checks() {
        let mut map = map();
        let c = map.content.clone();
        let at = map.player_start;
        let scrap = c.item_type_index("scrap").unwrap();
        paint(&mut map, Brush::Item(scrap), at).unwrap();
        assert!(map.floor_items.iter().any(|f| f.at == at));
        paint(&mut map, Brush::Cable(0), at).unwrap();
        assert_eq!(map.map.cable_at(at), Some(0));
        let steel = c.material_index("steel").unwrap();
        paint(&mut map, Brush::Material(steel), at).unwrap();
        assert_eq!(map.map.material_index(at), Some(steel));
        // A bulkhead can't go where the player starts.
        let bulkhead = c.structure_index("bulkhead").unwrap();
        assert!(paint(&mut map, Brush::Structure(bulkhead), at).is_err());
        let locker = c.furniture_index("locker").unwrap();
        let free = super::super::tests::free_floor(&map);
        paint(&mut map, Brush::Furniture(locker), free).unwrap();
        assert_eq!(
            map.furniture_at(free).map(|n| map.furniture[n].kind),
            Some(locker)
        );
    }
}
