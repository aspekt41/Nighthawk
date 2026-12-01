//! Decks of different sizes and ships of any shape.
//!
//! The sim's [`crate::Map`] is one box, every deck the same size. A map
//! file that names an `outside` structure (deep space) can draw each deck
//! at its own size, and rows of different lengths: the loader places each
//! deck at its `origin` (`[column, row]` in the box, `[0, 0]` if left out)
//! and fills everything not drawn with `outside`. Space then lies around
//! the hull wherever the ship's shape leaves it, and the hull beside it
//! loses heat as the map's edge does.
//!
//! It works by padding the file before the rest of the loader sees it, so
//! nothing else changes: every row becomes as wide as the box, decks
//! without enough rows get more, and the deck's `wiring`, `furniture`,
//! `stock` and `items` move by its origin.

use super::{LegendEntry, MapError, MapFile};

/// The character the padding is drawn with. No one types it, so it never
/// clashes with a legend's own characters.
pub(super) const PAD: char = '\u{0}';

/// Pads every deck of `file` to one box, if it names an `outside`
/// structure. Without one, decks keep their own sizes (and the loader
/// checks they're all the same), and `origin` is an error.
pub(super) fn pad(file: &mut MapFile) -> Result<(), MapError> {
    let Some(outside) = file.outside.clone() else {
        return match file.decks.iter().position(|d| d.origin.is_some()) {
            Some(deck) => Err(MapError::NeedsOutside { deck }),
            None => Ok(()),
        };
    };
    file.legend
        .insert(PAD.to_string(), LegendEntry::Id(outside));
    let origin = |d: &super::DeckFile| d.origin.unwrap_or([0, 0]);
    let width = |d: &super::DeckFile| d.rows.iter().map(|r| r.chars().count()).max();
    let box_width = file
        .decks
        .iter()
        .map(|d| origin(d)[0] + width(d).unwrap_or(0))
        .max();
    let box_height = file.decks.iter().map(|d| origin(d)[1] + d.rows.len()).max();
    let (w, h) = (box_width.unwrap_or(0), box_height.unwrap_or(0));
    for deck in &mut file.decks {
        let [x, y] = origin(deck);
        let rows = std::mem::take(&mut deck.rows);
        let blank = || PAD.to_string().repeat(w);
        let drawn = rows.into_iter().map(|r| {
            let after = w - x - r.chars().count();
            format!(
                "{}{r}{}",
                PAD.to_string().repeat(x),
                PAD.to_string().repeat(after)
            )
        });
        deck.rows = std::iter::repeat_with(blank).take(y).chain(drawn).collect();
        deck.rows.resize_with(h, blank);
        shift(&mut deck.wiring, [x, y]);
        shift(&mut deck.furniture, [x, y]);
        for at in deck
            .stock
            .iter_mut()
            .map(|s| s.at_mut())
            .chain(deck.items.iter_mut().map(|i| i.at_mut()))
        {
            *at = [at[0] + x, at[1] + y];
        }
    }
    Ok(())
}

/// Moves rows drawn over a deck (its wiring or furniture) by `[x, y]`.
fn shift(rows: &mut Vec<String>, [x, y]: [usize; 2]) {
    if rows.is_empty() {
        return;
    }
    let moved = rows.iter().map(|r| format!("{}{r}", " ".repeat(x)));
    *rows = std::iter::repeat_n(String::new(), y).chain(moved).collect();
}

#[cfg(test)]
mod tests {
    use crate::map_file::{MapError, parse_map_for_tests as parse_map, write_map};
    use crate::pos::Pos;
    use serde_json::{Value, json};

    /// A two-deck ship: a 5 × 3 room below, and a 3 × 3 one above it at
    /// `[2, 1]`, with cable, furniture, stock and items on the upper deck.
    fn ship() -> Value {
        json!({
            "id": "odd", "name": "Odd", "outside": "space",
            "legend": { "#": "wall", ".": "floor", ">": "stairs_up", "<": "stairs_down", "_": "space" },
            "wiring_legend": { "=": "cable" },
            "furniture_legend": { "c": "cabinet" },
            "decks": [
                { "rows": [ "#####", "#@.>#", "#####" ] },
                { "origin": [2, 0], "rows": [ "###", "#<#", "###", "_#" ],
                  "wiring": [ "", " =" ], "furniture": [], "items": [] },
            ],
        })
    }

    fn load(map: &Value) -> Result<crate::map_file::LoadedMap, MapError> {
        parse_map(&map.to_string())
    }

    #[test]
    fn decks_of_different_sizes_are_padded_with_space_at_their_origin() {
        let map = load(&ship()).unwrap();
        assert_eq!((map.map.width(), map.map.height()), (5, 4));
        let id = |p| &map.content.structures()[usize::from(map.map.structure_index(p).unwrap())].id;
        assert_eq!(id(Pos::new(0, 0, 1)), "space", "left of the upper deck");
        assert_eq!(id(Pos::new(3, 1, 1)), "stairs_down");
        assert_eq!(id(Pos::new(0, 3, 0)), "space", "below the lower deck");
        assert_eq!(id(Pos::new(4, 3, 1)), "space", "after a short row");
        assert!(
            map.map.cable_at(Pos::new(3, 1, 1)).is_some(),
            "the cable moved too"
        );
    }

    #[test]
    fn layers_and_lists_move_with_their_deck() {
        let mut ship = ship();
        ship["decks"][1]["rows"] = json!(["#####", "#...#", "#..<#", "#####"]);
        ship["decks"][1]["furniture"] = json!(["", "  c"]);
        ship["decks"][1]["stock"] = json!([ { "at": [2, 1], "contents": [ { "item": "cell" } ] } ]);
        ship["decks"][1]["items"] = json!([ { "at": [3, 1], "items": [ { "item": "scrap" } ] } ]);
        ship["decks"][1]["origin"] = json!([0, 0]);
        ship["decks"][0]["origin"] = json!([0, 1]);
        let map = load(&ship).unwrap();
        assert_eq!(map.player_start, Pos::new(1, 2, 0));
        assert_eq!(map.furniture[0].at, Pos::new(2, 1, 1));
        assert_eq!(map.floor_items[0].at, Pos::new(3, 1, 1));
    }

    #[test]
    fn an_origin_needs_an_outside_to_fill_around_it() {
        let mut ship = ship();
        ship.as_object_mut().unwrap().remove("outside");
        let error = load(&ship).unwrap_err();
        assert!(matches!(error, MapError::NeedsOutside { deck: 1 }));
        assert!(error.to_string().contains("needs an outside"));
    }

    #[test]
    fn a_padded_map_is_written_back_at_its_own_size() {
        let text = ship().to_string();
        let map = parse_map(&text).unwrap();
        let written = write_map(&map, Some(&text)).unwrap();
        assert!(written.contains("\"origin\": [2, 0]"), "{written}");
        assert!(written.contains("\"outside\": \"space\""), "{written}");
        assert!(
            written.contains("\"_#\""),
            "space inside the rows stays: {written}"
        );
        assert_eq!(parse_map(&written).unwrap(), map);
        // Without the older text, every tile is drawn, space and all.
        let full = write_map(&map, None).unwrap();
        assert!(!full.contains("origin"), "{full}");
        assert_eq!(parse_map(&full).unwrap(), map);
    }

    #[test]
    fn a_deck_that_is_all_space_is_written_as_one_empty_row() {
        let mut ship = ship();
        ship["decks"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "rows": [ "_" ] }));
        let text = ship.to_string();
        let map = parse_map(&text).unwrap();
        let written = write_map(&map, Some(&text)).unwrap();
        assert!(
            written.contains("\"rows\": [\n        \"\"\n      ]"),
            "{written}"
        );
        assert_eq!(parse_map(&written).unwrap(), map);
    }
}
