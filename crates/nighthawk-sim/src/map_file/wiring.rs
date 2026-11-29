//! The ship's cable in a map file (decision D76).
//!
//! A child module of `map_file`. Each deck may draw its cable as rows of
//! characters, laid over its tile rows, and the map's `wiring_legend` says
//! which kind of cable each character is:
//!
//! ```json
//! "wiring_legend": { "=": "cable", "%": "burnt_cable" },
//! "decks": [ { "rows": ["#G#o#", "#.@.#"], "wiring": [" ===="] } ]
//! ```
//!
//! A space is no cable. Wiring rows may be shorter than the deck's rows,
//! and there may be fewer of them: what's left out has no cable.

use std::collections::HashMap;
use std::fmt;

use crate::content::Content;
use crate::map::Map;
use crate::pos::Pos;

/// A mistake in a map's wiring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WiringError {
    /// A legend key that isn't one character, or is a space (which always
    /// means no cable).
    BadKey { key: String },
    /// A legend entry naming a kind of cable that isn't defined.
    UnknownCable { glyph: char, cable: String },
    /// More wiring rows than the deck has rows.
    TooManyRows { deck: usize, rows: usize },
    /// A wiring row longer than the deck is wide.
    TooWide { deck: usize, row: usize },
    /// A character the wiring legend doesn't have.
    UnknownGlyph {
        glyph: char,
        deck: usize,
        row: usize,
        col: usize,
    },
}

impl fmt::Display for WiringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WiringError::BadKey { key } => write!(
                f,
                "wiring_legend key {key:?} must be one character, and not a space"
            ),
            WiringError::UnknownCable { glyph, cable } => write!(
                f,
                "wiring_legend {glyph:?} names {cable:?}, which isn't a kind of cable"
            ),
            WiringError::TooManyRows { deck, rows } => write!(
                f,
                "deck {deck} has more wiring rows than tile rows ({rows})"
            ),
            WiringError::TooWide { deck, row } => {
                write!(f, "deck {deck}, wiring row {row} is wider than the deck")
            }
            WiringError::UnknownGlyph {
                glyph,
                deck,
                row,
                col,
            } => write!(
                f,
                "deck {deck}, wiring row {row}, column {col}: {glyph:?} is not in the wiring_legend"
            ),
        }
    }
}

impl std::error::Error for WiringError {}

/// The wiring legend as kinds of cable by character.
pub(super) fn wiring_legend(
    legend: &HashMap<String, String>,
    content: &Content,
) -> Result<HashMap<char, u16>, WiringError> {
    let mut glyphs = HashMap::new();
    for (key, cable) in legend {
        let mut chars = key.chars();
        let (Some(glyph), None) = (chars.next(), chars.next()) else {
            return Err(WiringError::BadKey { key: key.clone() });
        };
        if glyph == ' ' {
            return Err(WiringError::BadKey { key: key.clone() });
        }
        let kind = content
            .cable_index(cable)
            .ok_or_else(|| WiringError::UnknownCable {
                glyph,
                cable: cable.clone(),
            })?;
        glyphs.insert(glyph, kind);
    }
    Ok(glyphs)
}

/// Lays deck number `z`'s wiring `rows` on `map`, which is `width` wide
/// and has `height` rows on each deck.
pub(super) fn lay(
    map: &mut Map,
    z: usize,
    rows: &[String],
    legend: &HashMap<char, u16>,
) -> Result<(), WiringError> {
    let (width, height) = (map.width(), map.height());
    if i64::try_from(rows.len()).unwrap_or(i64::MAX) > i64::from(height) {
        return Err(WiringError::TooManyRows {
            deck: z,
            rows: rows.len(),
        });
    }
    for (y, row) in rows.iter().enumerate() {
        if i64::try_from(row.chars().count()).unwrap_or(i64::MAX) > i64::from(width) {
            return Err(WiringError::TooWide { deck: z, row: y });
        }
        for (x, glyph) in row.chars().enumerate().filter(|&(_, g)| g != ' ') {
            let kind = legend.get(&glyph).ok_or(WiringError::UnknownGlyph {
                glyph,
                deck: z,
                row: y,
                col: x,
            })?;
            let at = Pos::new(to_i32(x), to_i32(y), to_i32(z));
            map.set_cable(at, Some(*kind));
        }
    }
    Ok(())
}

/// A row, column or deck number as a coordinate. Maps are small, so it
/// always fits.
fn to_i32(n: usize) -> i32 {
    i32::try_from(n).expect("map sizes fit in an i32")
}

#[cfg(test)]
mod tests {
    use crate::map_file::{MapError, parse_map_for_tests as parse_map};
    use crate::pos::Pos;

    /// A 4 × 2 room with `wiring_legend` and the deck's `wiring` rows.
    fn with_wiring(legend: &str, wiring: &str) -> Result<crate::LoadedMap, MapError> {
        let rows = ["####", "#@.#"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "wall", ".": "floor" }},
                  "wiring_legend": {legend},
                  "decks": [ {{ "rows": {rows:?}, "wiring": {wiring} }} ] }}"##
        );
        parse_map(&json)
    }

    fn error_of(legend: &str, wiring: &str) -> String {
        with_wiring(legend, wiring).unwrap_err().to_string()
    }

    #[test]
    fn wiring_rows_lay_each_kind_of_cable_where_drawn() {
        let loaded = with_wiring(r#"{ "=": "cable", "%": "burnt" }"#, r#"["=%", "  ="]"#);
        let map = loaded.unwrap().map;
        assert_eq!(map.cable_at(Pos::new(0, 0, 0)), Some(0));
        assert_eq!(map.cable_at(Pos::new(1, 0, 0)), Some(1));
        assert_eq!(map.cable_at(Pos::new(2, 1, 0)), Some(0));
        assert_eq!(map.cable_at(Pos::new(3, 0, 0)), None, "short rows: none");
        assert_eq!(map.cable_at(Pos::new(0, 1, 0)), None, "a space: none");
    }

    #[test]
    fn a_map_without_wiring_has_no_cable() {
        let rows = ["#@#"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "wall" }},
                  "decks": [ {{ "rows": {rows:?} }} ] }}"##
        );
        let map = parse_map(&json).unwrap().map;
        assert!(map.positions().all(|p| map.cable_at(p).is_none()));
    }

    #[test]
    fn wiring_mistakes_say_where_they_are() {
        let cable = r#"{ "=": "cable" }"#;
        let cases = [
            (
                r#"{ "==": "cable" }"#,
                "[]",
                r#"wiring_legend key "==" must be one character, and not a space"#,
            ),
            (
                r#"{ " ": "cable" }"#,
                "[]",
                r#"wiring_legend key " " must be one character, and not a space"#,
            ),
            (
                r#"{ "=": "rope" }"#,
                "[]",
                r#"wiring_legend '=' names "rope", which isn't a kind of cable"#,
            ),
            (
                cable,
                r#"["", "", ""]"#,
                "deck 0 has more wiring rows than tile rows (3)",
            ),
            (
                cable,
                r#"["====="]"#,
                "deck 0, wiring row 0 is wider than the deck",
            ),
            (
                cable,
                r#"["", " x"]"#,
                "deck 0, wiring row 1, column 1: 'x' is not in the wiring_legend",
            ),
        ];
        for (legend, wiring, expected) in cases {
            assert_eq!(error_of(legend, wiring), expected);
        }
    }
}
