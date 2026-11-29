//! Construction: building structures and furniture (decisions D74, D75).
//!
//! A *construction* is content in `data/constructions/*.json`: what it
//! builds (a structure, like a partition wall, or a kind of furniture,
//! like a locker), what it can be built on (deck plating, say), the items
//! it uses up, the tool levels it needs, how long it takes, and what the
//! result is made of. Crafts (`craft.rs`) make items you carry; recipes
//! (`recipe.rs`) change what's already there; constructions put something
//! new on a tile.
//!
//! As with crafts, you know a construction once you've carried every kind
//! of item it uses (D56): the world works that out from the same list of
//! kinds you've carried.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::content::{ContentFile, FileError, first_duplicate, read_all};
use crate::craft::CraftMaterial;
use crate::furniture::FurnitureTypes;
use crate::hash::Fnv64;
use crate::item::ItemTypes;
use crate::material::Materials;
use crate::quality::{LevelError, Levels, Qualities, hash_levels};
use crate::recipe::Use;
use crate::structure::Structures;
use crate::wiring::CableTypes;

/// One construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Construction {
    pub id: String,
    /// The id of the structure it turns the tile into, like
    /// `"partition_wall"`. (Or give `furniture` instead.)
    #[serde(default)]
    pub structure: Option<String>,
    /// The id of the kind of furniture it puts on the tile, like
    /// `"locker"`. A piece more than one tile across has the chosen tile
    /// as its top-left one. Instead of `structure`.
    #[serde(default)]
    pub furniture: Option<String>,
    /// The id of the kind of cable it runs through the tile (D76), under
    /// the floor or inside the wall, like `"cable"`. Instead of
    /// `structure` or `furniture`.
    #[serde(default)]
    pub cable: Option<String>,
    /// The ids of the structures it can be built on, like
    /// `["deck_plating"]`. Furniture needs floor you can walk on.
    pub on: Vec<String>,
    /// What it's made of: `own` (the default), the structure's or
    /// furniture's own material, or `from_used`, the first item used's.
    #[serde(default)]
    pub material: CraftMaterial,
    /// The items it uses up, from your pockets or furniture within reach,
    /// each optionally only of a material with a tag. You know it once
    /// you've carried every kind of item it uses. Optional: none, and then
    /// it's always known.
    #[serde(default)]
    pub uses: Vec<Use>,
    /// Tool levels it needs, all of them, like `{ "WRENCH": 1 }`. Optional.
    #[serde(default)]
    pub needs: Levels,
    /// How long it takes, in seconds.
    pub seconds: u32,
}

/// What a construction builds: a structure, a kind of furniture or a kind
/// of cable, by id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builds<'a> {
    Structure(&'a str),
    Furniture(&'a str),
    Cable(&'a str),
}

impl Construction {
    /// What it builds. Loading checks it names exactly one thing, so if
    /// it's neither a structure nor furniture, it's cable.
    pub fn builds(&self) -> Builds<'_> {
        match (&self.structure, &self.furniture) {
            (Some(structure), _) => Builds::Structure(structure),
            (None, Some(furniture)) => Builds::Furniture(furniture),
            (None, None) => Builds::Cable(self.cable.as_deref().unwrap_or_default()),
        }
    }

    fn hash_into(&self, h: &mut Fnv64) {
        // A 1 or 0 before each optional id, so `None` and `Some("")`
        // differ, then the lists with their lengths first.
        h.str(&self.id);
        for built in [&self.structure, &self.furniture, &self.cable] {
            match built {
                Some(id) => h.u8(1).str(id),
                None => h.u8(0),
            };
        }
        h.u64(self.on.len() as u64);
        for on in &self.on {
            h.str(on);
        }
        h.u8(u8::from(self.material == CraftMaterial::FromUsed))
            .u64(u64::from(self.seconds))
            .u64(self.uses.len() as u64);
        for used in &self.uses {
            h.str(&used.item)
                .u64(u64::from(used.count))
                .str(used.tag.as_deref().unwrap_or(""));
        }
        hash_levels(&self.needs, h);
    }
}

/// Every construction from the files in `data/constructions/`, saved as
/// just the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Constructions {
    list: Vec<Construction>,
}

impl Constructions {
    /// Every construction, in file order. Commands name one by its place
    /// here.
    pub fn list(&self) -> &[Construction] {
        &self.list
    }

    /// The list, changeable, for tests in other modules.
    #[cfg(test)]
    pub(crate) fn list_mut(&mut self) -> &mut Vec<Construction> {
        &mut self.list
    }

    /// Feeds every construction into a state hash.
    pub(crate) fn hash_into(&self, h: &mut Fnv64) {
        h.u64(self.list.len() as u64);
        for construction in &self.list {
            construction.hash_into(h);
        }
    }
}

/// Everything that can be wrong with the constructions files.
#[derive(Debug)]
pub enum ConstructionError {
    File(FileError),
    DuplicateId {
        id: String,
    },
    /// A construction naming a structure, furniture, item, tag or quality
    /// that isn't defined: `kind` is which ("an item"), `name` what it
    /// said.
    Unknown {
        construction: String,
        kind: &'static str,
        name: String,
    },
    /// Its `needs` names a level out of range.
    Needs {
        construction: String,
        error: LevelError,
    },
    /// A construction using none of something (`"count": 0`).
    UsesNone {
        construction: String,
        item: String,
    },
    /// Fields that make no sense: building nothing or two things, being
    /// built on nothing, furniture on something you can't walk on, taking
    /// no time, or a material from items it doesn't use.
    Problem {
        construction: String,
        problem: &'static str,
    },
}

impl fmt::Display for ConstructionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConstructionError::File(e) => write!(f, "invalid constructions file {e}"),
            ConstructionError::DuplicateId { id } => {
                write!(f, "construction {id:?} is defined twice")
            }
            ConstructionError::Unknown {
                construction,
                kind,
                name,
            } => write!(
                f,
                "construction {construction:?} names {name:?}, which isn't {kind}"
            ),
            ConstructionError::Needs {
                construction,
                error,
            } => write!(f, "construction {construction:?}'s needs: {error}"),
            ConstructionError::UsesNone { construction, item } => {
                write!(
                    f,
                    "construction {construction:?} uses a count of 0 {item:?}"
                )
            }
            ConstructionError::Problem {
                construction,
                problem,
            } => write!(f, "construction {construction:?} {problem}"),
        }
    }
}

impl std::error::Error for ConstructionError {}

/// The JSON shape of one file in `data/constructions/`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConstructionsFile {
    /// Optional: the JSON Schema this file follows, so editors can check
    /// it as you type (`"$schema": "../schema/constructions.schema.json"`).
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    constructions: Vec<Construction>,
}

/// What constructions may refer to.
pub(crate) struct ConstructionRefs<'a> {
    pub qualities: &'a Qualities,
    pub materials: &'a Materials,
    pub structures: &'a Structures,
    pub furniture: &'a FurnitureTypes,
    pub cables: &'a CableTypes,
    pub items: &'a ItemTypes,
}

/// What's wrong with naming two of structure, furniture and cable, or
/// none.
const NOT_ONE_THING: &str = "must build exactly one thing: a structure, furniture or cable";
/// What's wrong with an empty `on`.
const ON_NOTHING: &str = "can be built on nothing";
/// What's wrong with furniture on a structure you can't walk on.
const FURNITURE_OFF_FLOOR: &str = "builds furniture, which needs floor you can walk on";
/// What's wrong with a construction that takes no time.
const NO_TIME: &str = "must take at least 1 second";
/// What's wrong with `"material": "from_used"` and no `uses`.
const NOTHING_USED: &str = "takes its material from the items used, but uses none";

/// Parses and checks every constructions file: each builds one real thing
/// on real structures, uses real items with real tags, needs real
/// qualities, and takes time.
pub(crate) fn parse_constructions(
    files: &[ContentFile],
    refs: &ConstructionRefs,
) -> Result<Constructions, ConstructionError> {
    let list =
        read_all(files, |f: ConstructionsFile| f.constructions).map_err(ConstructionError::File)?;
    if let Some(id) = first_duplicate(list.iter().map(|c| c.id.as_str())) {
        return Err(ConstructionError::DuplicateId { id: id.into() });
    }
    for construction in &list {
        check_built(construction, refs)?;
        check_on(construction, refs)?;
        check_work(construction, refs)?;
        check_uses(construction, refs)?;
    }
    Ok(Constructions { list })
}

/// A `Problem` error for `construction`.
fn problem(construction: &Construction, problem: &'static str) -> ConstructionError {
    ConstructionError::Problem {
        construction: construction.id.clone(),
        problem,
    }
}

/// An `Unknown` error: `construction` names `name`, which isn't `kind`.
fn unknown(construction: &Construction, kind: &'static str, name: &str) -> ConstructionError {
    ConstructionError::Unknown {
        construction: construction.id.clone(),
        kind,
        name: name.into(),
    }
}

/// Checks it builds exactly one thing, and that the thing exists.
fn check_built(c: &Construction, refs: &ConstructionRefs) -> Result<(), ConstructionError> {
    let named = [&c.structure, &c.furniture, &c.cable];
    if named.iter().filter(|n| n.is_some()).count() != 1 {
        return Err(problem(c, NOT_ONE_THING));
    }
    let (exists, kind, id) = match c.builds() {
        Builds::Structure(id) => (refs.structures.index_of(id).is_some(), "a structure", id),
        Builds::Furniture(id) => (
            refs.furniture.index_of(id).is_some(),
            "a kind of furniture",
            id,
        ),
        Builds::Cable(id) => (refs.cables.index_of(id).is_some(), "a kind of cable", id),
    };
    match exists {
        true => Ok(()),
        false => Err(unknown(c, kind, id)),
    }
}

/// Checks what it's built on: at least one real structure, all of them
/// walkable if it builds furniture.
fn check_on(c: &Construction, refs: &ConstructionRefs) -> Result<(), ConstructionError> {
    if c.on.is_empty() {
        return Err(problem(c, ON_NOTHING));
    }
    let list = refs.structures.list();
    for id in &c.on {
        let Some(number) = refs.structures.index_of(id) else {
            return Err(unknown(c, "a structure", id));
        };
        if c.furniture.is_some() && !list[usize::from(number)].walkable {
            return Err(problem(c, FURNITURE_OFF_FLOOR));
        }
    }
    Ok(())
}

/// Checks how long it takes, where its material comes from, and its tool
/// levels.
fn check_work(c: &Construction, refs: &ConstructionRefs) -> Result<(), ConstructionError> {
    if c.seconds == 0 {
        return Err(problem(c, NO_TIME));
    }
    if c.material == CraftMaterial::FromUsed && c.uses.is_empty() {
        return Err(problem(c, NOTHING_USED));
    }
    refs.qualities
        .check(&c.needs)
        .map_err(|error| ConstructionError::Needs {
            construction: c.id.clone(),
            error,
        })
}

/// Checks every item it uses exists, at least once, with a real tag.
fn check_uses(c: &Construction, refs: &ConstructionRefs) -> Result<(), ConstructionError> {
    let tags = refs.materials.tags();
    for used in &c.uses {
        if refs.items.index_of(&used.item).is_none() {
            return Err(unknown(c, "an item", &used.item));
        }
        if used.count == 0 {
            return Err(ConstructionError::UsesNone {
                construction: c.id.clone(),
                item: used.item.clone(),
            });
        }
        if let Some(tag) = &used.tag
            && !tags.contains(&tag.as_str())
        {
            return Err(unknown(c, "a material tag", tag));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::furniture::tests::test_furniture;
    use crate::item::tests::test_items;
    use crate::material::tests::test_materials;
    use crate::quality::tests::test_qualities;
    use crate::structure::tests::test_structures;

    /// Test constructions: a `"wall"` on `"floor"` from 2 metal scrap, of
    /// the scrap's material, with SCREW 1 (60 s); a `"cabinet"` on
    /// `"floor"` from 1 scrap (30 s); and a `"bench"`, two tiles across,
    /// on `"floor"`, using nothing, so always known (10 s); and `"cable"`,
    /// run through a `"floor"` or a `"wall"` from 1 scrap (5 s).
    pub(crate) fn test_constructions_json() -> String {
        r#"{ "constructions": [
            { "id": "wall", "structure": "wall", "on": ["floor"], "material": "from_used",
              "seconds": 60, "uses": [ { "item": "scrap", "count": 2, "tag": "metal" } ],
              "needs": { "SCREW": 1 } },
            { "id": "cabinet", "furniture": "cabinet", "on": ["floor"], "seconds": 30,
              "uses": [ { "item": "scrap", "count": 1 } ] },
            { "id": "bench", "furniture": "bench", "on": ["floor"], "seconds": 10 },
            { "id": "cable", "cable": "cable", "on": ["floor", "wall"], "seconds": 5,
              "uses": [ { "item": "scrap", "count": 1 } ] }
        ] }"#
            .into()
    }

    fn parse_test(json: &str) -> Result<Constructions, ConstructionError> {
        let (qualities, materials, items) = (test_qualities(), test_materials(), test_items());
        let (structures, furniture) = (test_structures(), test_furniture());
        let cables = crate::wiring::tests::test_cables();
        let refs = ConstructionRefs {
            qualities: &qualities,
            materials: &materials,
            structures: &structures,
            furniture: &furniture,
            cables: &cables,
            items: &items,
        };
        parse_constructions(&[ContentFile::new("walls.json", json)], &refs)
    }

    /// The parsed test constructions, for other modules' tests.
    pub(crate) fn test_constructions() -> Constructions {
        parse_test(&test_constructions_json()).expect("test constructions are valid")
    }

    fn error_of(json: &str) -> String {
        parse_test(json).unwrap_err().to_string()
    }

    #[test]
    fn a_valid_file_loads_with_its_defaults() {
        let constructions = test_constructions();
        let list = constructions.list();
        assert_eq!(list.len(), 4);
        assert_eq!(list[3].builds(), Builds::Cable("cable"));
        let (wall, cabinet, bench) = (&list[0], &list[1], &list[2]);
        assert_eq!(wall.builds(), Builds::Structure("wall"));
        assert_eq!(wall.material, CraftMaterial::FromUsed);
        assert_eq!(wall.needs.get("SCREW"), Some(&1));
        assert_eq!(cabinet.builds(), Builds::Furniture("cabinet"));
        assert_eq!(cabinet.material, CraftMaterial::Own);
        assert!(bench.uses.is_empty() && bench.needs.is_empty());
        let none = parse_test(r#"{ "constructions": [] }"#).unwrap();
        assert!(none.list().is_empty(), "a game may have no constructions");
    }

    /// The error from the test constructions with the first `from`
    /// changed to `to`.
    fn mangle(from: &str, to: &str) -> String {
        let json = test_constructions_json();
        assert!(json.contains(from), "{from}");
        error_of(&json.replacen(from, to, 1))
    }

    /// Checks each `(from, to, start of the error)`.
    fn check_errors(cases: &[(&str, &str, &str)]) {
        for &(from, to, expected) in cases {
            let error = mangle(from, to);
            assert!(error.starts_with(expected), "{error}");
        }
    }

    #[test]
    fn mistakes_in_the_file_or_its_fields_are_errors_naming_them() {
        check_errors(&[
            (
                "\"seconds\": 10",
                "\"second\": 10",
                "invalid constructions file walls.json",
            ),
            (
                "\"id\": \"bench\"",
                "\"id\": \"wall\"",
                "construction \"wall\" is defined twice",
            ),
            (
                "\"count\": 2",
                "\"count\": 0",
                "construction \"wall\" uses a count of 0 \"scrap\"",
            ),
            (
                "\"seconds\": 60",
                "\"seconds\": 0",
                "construction \"wall\" must take at least 1 second",
            ),
            (
                "\"SCREW\": 1",
                "\"SCREW\": 11",
                "construction \"wall\"'s needs:",
            ),
        ]);
    }

    #[test]
    fn naming_anything_that_does_not_exist_is_an_error() {
        check_errors(&[
            (
                "\"structure\": \"wall\"",
                "\"structure\": \"tower\"",
                "construction \"wall\" names \"tower\", which isn't a structure",
            ),
            (
                "\"furniture\": \"cabinet\"",
                "\"furniture\": \"throne\"",
                "construction \"cabinet\" names \"throne\", which isn't a kind of furniture",
            ),
            (
                "\"cable\": \"cable\"",
                "\"cable\": \"rope\"",
                "construction \"cable\" names \"rope\", which isn't a kind of cable",
            ),
            (
                "\"on\": [\"floor\"], \"material\"",
                "\"on\": [\"lawn\"], \"material\"",
                "construction \"wall\" names \"lawn\", which isn't a structure",
            ),
            (
                "\"item\": \"scrap\", \"count\": 2",
                "\"item\": \"glue\", \"count\": 2",
                "construction \"wall\" names \"glue\", which isn't an item",
            ),
            (
                "\"tag\": \"metal\"",
                "\"tag\": \"shiny\"",
                "construction \"wall\" names \"shiny\", which isn't a material tag",
            ),
        ]);
    }

    #[test]
    fn a_construction_must_build_one_thing_on_something_that_suits_it() {
        let one = |fields: &str| {
            error_of(&format!(
                r#"{{ "constructions": [ {{ "id": "odd", "seconds": 1, {fields} }} ] }}"#
            ))
        };
        let odd = |problem: &str| format!("construction \"odd\" {problem}");
        assert_eq!(one(r#""on": ["floor"]"#), odd(NOT_ONE_THING));
        assert_eq!(
            one(r#""on": ["floor"], "structure": "wall", "furniture": "crate""#),
            odd(NOT_ONE_THING)
        );
        assert_eq!(one(r#""on": [], "structure": "wall""#), odd(ON_NOTHING));
        assert_eq!(
            one(r#""on": ["wall"], "furniture": "crate""#),
            odd(FURNITURE_OFF_FLOOR)
        );
        assert_eq!(
            one(r#""on": ["floor"], "structure": "wall", "material": "from_used""#),
            odd(NOTHING_USED)
        );
        // A structure can be built on anything, even on a wall.
        let fine = r#"{ "constructions": [ { "id": "ok", "seconds": 1,
                       "structure": "floor", "on": ["wall"] } ] }"#;
        assert!(parse_test(fine).is_ok());
    }

    #[test]
    fn everything_about_a_construction_is_part_of_the_hash() {
        let hash = |constructions: &Constructions| {
            let mut h = Fnv64::new();
            constructions.hash_into(&mut h);
            h.finish()
        };
        let base = test_constructions();
        let changes: [fn(&mut Construction); 12] = [
            |c| c.cable = Some("cable".into()),
            |c| c.id.push('!'),
            |c| c.structure = None,
            |c| c.furniture = Some("crate".into()),
            |c| c.on.push("wall".into()),
            |c| c.material = CraftMaterial::Own,
            |c| c.seconds += 1,
            |c| c.uses[0].count += 1,
            |c| c.uses[0].tag = None,
            |c| c.uses[0].item.push('!'),
            |c| c.on[0].push('!'),
            |c| {
                c.needs.insert("WELD".into(), 1);
            },
        ];
        for change in changes {
            let mut changed = base.clone();
            change(&mut changed.list[0]);
            assert_ne!(hash(&base), hash(&changed), "{:?}", changed.list[0]);
        }
    }
}
