//! Finding things on a map: every tile whose structure, cable,
//! furniture, floor items or items inside furniture (and inside those
//! items' pockets and cell slots) have an id or name containing some
//! text. That answers the owner's question "show me all the lockers that
//! hold laser cutters": find `laser_cutter`, and every such locker lights
//! up.

use std::collections::BTreeSet;

use nighthawk_sim::{Content, Item, LoadedMap, Pos};

/// A position's place in reading order: deck, then row, then column.
/// Sorting by it puts matches in the order `n` visits them.
pub fn reading(p: Pos) -> (i32, i32, i32) {
    (p.z, p.y, p.x)
}

/// Whether `id` or `name` contains `query`, which is already lower case.
fn names_it(query: &str, id: &str, name: &str) -> bool {
    id.to_lowercase().contains(query) || name.to_lowercase().contains(query)
}

/// Whether `item`, or anything inside it, is named by `query`.
fn item_matches(content: &Content, query: &str, item: &Item) -> bool {
    let kind = &content.item_types()[usize::from(item.kind)];
    // `iter().flatten()` walks every item in every pocket, as one list.
    let mut inside = item.pockets.iter().flatten().chain(item.cell.as_deref());
    names_it(query, &kind.id, &kind.name) || inside.any(|i| item_matches(content, query, i))
}

/// Every position on `map` that `query` finds, in reading order. An
/// empty query finds nothing.
pub fn matches(map: &LoadedMap, query: &str) -> Vec<Pos> {
    let query = query.to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let content = &map.content;
    // A set keyed by reading order keeps each tile once, already sorted.
    let mut found = BTreeSet::new();
    for p in map.map.positions() {
        let structure = map.map.structure_index(p);
        let structure = structure.map(|n| &content.structures()[usize::from(n)]);
        let cable = map.map.cable_at(p);
        let cable = cable.map(|n| &content.cables()[usize::from(n)]);
        let structure_hit = structure.is_some_and(|s| names_it(&query, &s.id, &s.name));
        if structure_hit || cable.is_some_and(|c| names_it(&query, &c.id, &c.name)) {
            found.insert(reading(p));
        }
    }
    let floor = map.floor_items.iter();
    let floor = floor.filter(|f| item_matches(content, &query, &f.item));
    found.extend(floor.map(|f| reading(f.at)));
    for piece in &map.furniture {
        let kind = &content.furniture()[usize::from(piece.kind)];
        let mut held = piece.contents.iter();
        if names_it(&query, &kind.id, &kind.name) || held.any(|i| item_matches(content, &query, i))
        {
            found.extend(piece.tiles(kind).map(reading));
        }
    }
    found
        .into_iter()
        .map(|(z, y, x)| Pos::new(x, y, z))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load_start_map;

    #[test]
    fn an_empty_query_finds_nothing() {
        assert!(matches(&load_start_map(Some("aft_ring")).unwrap(), "").is_empty());
    }

    #[test]
    fn lockers_holding_a_laser_cutter_are_found_by_what_they_hold() {
        let map = load_start_map(Some("aft_ring")).unwrap();
        let found = matches(&map, "Laser_Cutter");
        assert!(!found.is_empty());
        let cutter = map.content.item_type_index("basic_laser_cutter").unwrap();
        for p in &found {
            let n = map.furniture_at(*p);
            let held = n.map(|n| &map.furniture[n].contents);
            let on_floor = map.floor_items.iter().any(|f| f.at == *p);
            let has = held.is_some_and(|h| h.iter().any(|i| i.kind == cutter));
            assert!(has || on_floor, "{p:?}");
        }
    }

    #[test]
    fn structures_cable_and_floor_items_are_found_in_reading_order() {
        let mut map = load_start_map(Some("aft_ring")).unwrap();
        let bulkheads = matches(&map, "bulkhead");
        assert!(bulkheads.len() > 10);
        let order: Vec<_> = bulkheads.iter().map(|&p| reading(p)).collect();
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(order, sorted);
        let at = map.player_start;
        map.set_cable(at, Some(0)).unwrap();
        let cable = &map.content.cables()[0].id.clone();
        assert!(matches(&map, cable).contains(&at));
        let scrap = matches(&map, "scrap");
        assert!(
            scrap
                .iter()
                .any(|p| map.floor_items.iter().any(|f| f.at == *p))
        );
    }

    #[test]
    fn items_inside_items_are_found_too() {
        let mut map = load_start_map(Some("aft_ring")).unwrap();
        let types = map.content.item_types();
        let pocketed = types.iter().position(|t| !t.pockets().is_empty()).unwrap();
        let pocketed = u16::try_from(pocketed).unwrap();
        let scrap = map.content.item_type_index("scrap").unwrap();
        let mut outer = Item::new(pocketed, 0, types);
        outer.pockets[0].push(Item::new(scrap, 0, types));
        let at = map.player_start;
        assert!(!matches(&map, "scrap").contains(&at));
        map.put_item(at, outer).unwrap();
        assert!(matches(&map, "scrap").contains(&at));
    }
}
