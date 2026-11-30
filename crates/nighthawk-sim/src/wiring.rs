//! Wiring: the ship's cable, and the networks it joins (decision D76).
//!
//! Cable is hidden, RimWorld-style: its own layer on the map, one cable at
//! most per tile, run under floors and inside walls (so it reaches an
//! emergency light set into a bulkhead). Kinds of cable are content in
//! `data/cables/*.json`: a working cable, a burnt-out one, a switch on and
//! a switch off. What one does is a single property, whether it
//! `conducts`.
//!
//! A *network* is a connected run of conducting cable: each cable joins
//! the cables on the four tiles beside it on the same deck. A machine (a
//! structure or furniture that supplies or draws power) is on the network
//! of the cable under it. Networks aren't saved: they're worked out again
//! from the cable whenever they're needed ([`find_networks`]).

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::content::{ContentFile, FileError, first_duplicate, read_all};
use crate::hash::Fnv64;
use crate::map::Map;
use crate::material::Materials;
use crate::pos::{Dir, Pos};

/// One kind of cable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CableType {
    /// How maps, recipes and constructions refer to it, like `"cable"`.
    pub id: String,
    /// How it's shown to the player, like "power cable".
    pub name: String,
    /// A sentence or two for look mode.
    pub description: String,
    /// The character the power overlay draws it with.
    pub glyph: char,
    /// The id of the material it's made of.
    pub material: String,
    /// Power passes along it. Optional: `true`. A burnt-out cable, or a
    /// switch that's off, conducts nothing, and so splits the network.
    #[serde(default = "yes")]
    pub conducts: bool,
}

/// The default `conducts`.
fn yes() -> bool {
    true
}

impl CableType {
    fn hash_into(&self, h: &mut Fnv64) {
        h.str(&self.id)
            .str(&self.name)
            .str(&self.description)
            .u64(u64::from(self.glyph))
            .str(&self.material)
            .u8(u8::from(self.conducts));
    }
}

/// Every kind of cable from the files in `data/cables/`, saved as just
/// the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CableTypes {
    list: Vec<CableType>,
}

impl CableTypes {
    /// Every kind, in file order. A tile's cable is an index into this.
    pub fn list(&self) -> &[CableType] {
        &self.list
    }

    /// The number of the kind with this id, if there is one.
    pub fn index_of(&self, id: &str) -> Option<u16> {
        let i = self.list.iter().position(|c| c.id == id)?;
        u16::try_from(i).ok()
    }

    /// Feeds every kind into a state hash.
    pub(crate) fn hash_into(&self, h: &mut Fnv64) {
        h.u64(self.list.len() as u64);
        for cable in &self.list {
            cable.hash_into(h);
        }
    }
}

/// Everything that can be wrong with the cables files.
#[derive(Debug)]
pub enum CableError {
    File(FileError),
    DuplicateId { id: String },
    UnknownMaterial { cable: String, material: String },
}

impl fmt::Display for CableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CableError::File(e) => write!(f, "invalid cables file {e}"),
            CableError::DuplicateId { id } => write!(f, "cable {id:?} is defined twice"),
            CableError::UnknownMaterial { cable, material } => write!(
                f,
                "cable {cable:?} is made of {material:?}, which isn't a material"
            ),
        }
    }
}

impl std::error::Error for CableError {}

/// The JSON shape of one file in `data/cables/`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CablesFile {
    /// Optional: the JSON Schema this file follows, so editors can check
    /// it as you type (`"$schema": "../schema/cables.schema.json"`).
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    cables: Vec<CableType>,
}

/// Parses and checks every cables file: ids are unique and materials real.
pub(crate) fn parse_cables(
    files: &[ContentFile],
    materials: &Materials,
) -> Result<CableTypes, CableError> {
    let list = read_all(files, |f: CablesFile| f.cables).map_err(CableError::File)?;
    if let Some(id) = first_duplicate(list.iter().map(|c| c.id.as_str())) {
        return Err(CableError::DuplicateId { id: id.into() });
    }
    if let Some(c) = list
        .iter()
        .find(|c| materials.index_of(&c.material).is_none())
    {
        return Err(CableError::UnknownMaterial {
            cable: c.id.clone(),
            material: c.material.clone(),
        });
    }
    Ok(CableTypes { list })
}

/// Marks a tile on no network, in the list of networks the grid works out.
pub const NO_NETWORK: u32 = u32::MAX;

/// The ship's wiring: what the power grid is built on each second, worked
/// out from the cable and the structures (D90). It changes only when
/// cable is laid or taken up, a structure changes, or something breaks or
/// is mended, so the map keeps it ([`Map::wiring`]) until one of those
/// happens, rather than the grid finding it every second.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Wiring {
    /// For each tile, in map order, its cable's network, or [`NO_NETWORK`]
    /// (see [`find_networks`]).
    pub(crate) network: Vec<u32>,
    /// How many networks there are.
    pub(crate) networks: usize,
    /// Every working structure on a network that supplies or draws power,
    /// in map order.
    pub(crate) machines: Vec<Machine>,
    /// Whether any working structure, on a network or not, supplies
    /// power.
    pub(crate) supplies: bool,
    /// Every tile with cable on a network, in map order: its tile, its
    /// network, and whether its structure is one that supplies power
    /// (working or not). What wears as power flows (D89).
    pub(crate) cables: Vec<(usize, u32, bool)>,
}

/// A working structure on a network that supplies or draws power: its
/// tile, network, the watts it supplies and draws, and its priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Machine {
    pub(crate) tile: usize,
    pub(crate) network: u32,
    pub(crate) supplies_w: u32,
    pub(crate) draws_w: u32,
    pub(crate) priority: u8,
}

/// Which network each tile's cable is on, in map order: a number counting
/// from 0, or [`NO_NETWORK`] for a tile with no cable or one that doesn't
/// conduct. Networks are numbered in the order their first tile comes in
/// the map, so the answer is always the same for the same cable.
///
/// It's a *flood fill*: from each conducting cable not yet numbered, give
/// it the next number and spread that number to every conducting cable
/// joined to it, by keeping a list of tiles still to visit.
pub(crate) fn find_networks(map: &Map, kinds: &[CableType]) -> Vec<u32> {
    // Cable worn to nothing conducts nothing either (D89).
    let conducts = |p: Pos| {
        let kind = map.cable_at(p).and_then(|k| kinds.get(usize::from(k)));
        kind.is_some_and(|k| k.conducts) && map.cable_condition(p) > 0
    };
    let mut network = vec![NO_NETWORK; map.tile_count()];
    let mut next = 0;
    for start in map.positions().filter(|&p| conducts(p)) {
        let i = map.index_of(start).expect("a position on the map");
        if network[i] == NO_NETWORK {
            network[i] = next;
            spread(map, &mut network, start, &conducts);
            next += 1;
        }
    }
    network
}

/// Gives every conducting cable joined to the one at `start` the same
/// network number as it, visiting a list of tiles still to look around.
fn spread(map: &Map, network: &mut [u32], start: Pos, conducts: &impl Fn(Pos) -> bool) {
    let number = network[map.index_of(start).expect("a position on the map")];
    let mut to_visit = vec![start];
    while let Some(p) = to_visit.pop() {
        let around = [Dir::North, Dir::East, Dir::South, Dir::West].map(|d| p.step(d));
        for q in around {
            // `let … else` keeps going only for a tile on the map whose
            // cable conducts and isn't numbered yet.
            let Some(j) = map.index_of(q).filter(|&j| network[j] == NO_NETWORK) else {
                continue;
            };
            if conducts(q) {
                network[j] = number;
                to_visit.push(q);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::map::Tile;
    use crate::material::tests::test_materials;

    /// Test cables, all steel: a `"cable"` (glyph `=`) and a `"burnt"`
    /// one (`%`) that conducts nothing; a switch on (`"switch_on"`, `/`)
    /// and off (`"switch_off"`, `|`).
    pub(crate) fn test_cables_json() -> String {
        r#"{ "cables": [
            { "id": "cable", "name": "cable", "description": "A cable.", "glyph": "=",
              "material": "steel" },
            { "id": "burnt", "name": "burnt cable", "description": "Burnt.", "glyph": "%",
              "material": "steel", "conducts": false },
            { "id": "switch_on", "name": "switch (on)", "description": "On.", "glyph": "/",
              "material": "steel" },
            { "id": "switch_off", "name": "switch (off)", "description": "Off.",
              "glyph": "|", "material": "steel", "conducts": false }
        ] }"#
            .into()
    }

    /// The parsed test cables, for other modules' tests.
    pub(crate) fn test_cables() -> CableTypes {
        let files = [ContentFile::new("test.json", test_cables_json())];
        parse_cables(&files, &test_materials()).expect("test cables are valid")
    }

    fn error_of(json: &str) -> String {
        parse_cables(&[ContentFile::new("wire.json", json)], &test_materials())
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn a_valid_file_loads_and_cable_conducts_unless_it_says_not() {
        let cables = test_cables();
        assert_eq!(cables.list().len(), 4);
        assert!(cables.list()[0].conducts);
        assert!(!cables.list()[1].conducts);
        assert_eq!(cables.index_of("switch_off"), Some(3));
        assert_eq!(cables.index_of("rope"), None);
    }

    #[test]
    fn mistakes_are_errors_naming_the_file_or_the_cable() {
        let json = test_cables_json();
        let mangled = json.replacen("\"glyph\": \"=\"", "\"glif\": \"=\"", 1);
        assert!(error_of(&mangled).starts_with("invalid cables file wire.json"));
        let twice = json.replacen("\"burnt\"", "\"cable\"", 1);
        assert_eq!(error_of(&twice), "cable \"cable\" is defined twice");
        let gold = json.replacen("\"steel\"", "\"gold\"", 1);
        assert_eq!(
            error_of(&gold),
            "cable \"cable\" is made of \"gold\", which isn't a material"
        );
    }

    #[test]
    fn everything_about_a_cable_is_part_of_the_hash() {
        let hash = |cables: &CableTypes| {
            let mut h = Fnv64::new();
            cables.hash_into(&mut h);
            h.finish()
        };
        let base = test_cables();
        let changes: [fn(&mut CableType); 6] = [
            |c| c.id.push('!'),
            |c| c.name.push('!'),
            |c| c.description.push('!'),
            |c| c.glyph = '#',
            |c| c.material.push('!'),
            |c| c.conducts = false,
        ];
        for change in changes {
            let mut changed = base.clone();
            change(&mut changed.list[0]);
            assert_ne!(hash(&base), hash(&changed), "{:?}", changed.list[0]);
        }
    }

    /// A 6 × 3 map, one deck, with cable kinds laid as `rows` say: `=`
    /// cable, `%` burnt, a space none. A second deck above has cable on
    /// every tile, to show networks don't climb.
    fn wired(rows: [&str; 3]) -> Map {
        let mut map = Map::filled(6, 3, 2, Tile::default());
        for (y, row) in (0..).zip(rows) {
            for (x, c) in (0..).zip(row.chars()) {
                let kind = match c {
                    '=' => Some(0),
                    '%' => Some(1),
                    _ => None,
                };
                map.set_cable(Pos::new(x, y, 0), kind);
                map.set_cable(Pos::new(x, y, 1), Some(0));
            }
        }
        map
    }

    #[test]
    fn cable_joins_its_four_neighbours_and_a_break_splits_the_network() {
        let map = wired(["==%===", "=     ", "=  =  "]);
        let networks = find_networks(&map, test_cables().list());
        let at = |x, y, z| networks[map.index_of(Pos::new(x, y, z)).unwrap()];
        assert_eq!([at(0, 0, 0), at(1, 0, 0), at(0, 2, 0)], [0; 3]);
        assert_eq!(at(2, 0, 0), NO_NETWORK, "burnt cable is on none");
        assert_eq!([at(3, 0, 0), at(5, 0, 0)], [1, 1], "beyond the break");
        assert_eq!(at(3, 2, 0), 2, "diagonals don't join");
        assert_eq!(at(1, 1, 0), NO_NETWORK, "no cable");
        assert_eq!(at(0, 0, 1), 3, "the deck above is its own network");
    }
}
