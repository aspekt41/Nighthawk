//! Wear and maintenance (decision D89): what wears out while it runs, how
//! fast, and what keeps it going.
//!
//! *Upkeep* (an entry) is content in `data/wear/*.json`, loaded last because it names
//! things of every earlier kind: each entry names one structure, kind of
//! furniture or kind of cable, how slowly it wears when new
//! (`days_per_percent`), the tools that maintain it (`needs`), how long
//! maintaining it takes when it's worn right out (`seconds`), and the
//! parts it takes to repair once it's broken (`repair`). Anything without
//! an entry never wears, like your stasis chamber.
//!
//! Each thing that wears has a *condition*, from [`CONDITION_FULL`] (new)
//! down to 0 (broken). It wears only while it runs, and faster the more
//! worn it is: twice as fast for every tenth lost, so about 1% a day when
//! new, and gone within hours below a fifth ([`wear_per_second`]).

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::content::{ContentFile, FileError, read_all};
use crate::furniture::FurnitureTypes;
use crate::hash::Fnv64;
use crate::item::ItemTypes;
use crate::material::Materials;
use crate::quality::{LevelError, Levels, Qualities, hash_levels};
use crate::recipe::Use;
use crate::structure::Structures;
use crate::wiring::CableTypes;

/// A thing's condition when new: a whole number, so wear stays exact.
/// A billion leaves room to wear a little every second.
pub const CONDITION_FULL: u32 = 1_000_000_000;
/// One percent of [`CONDITION_FULL`].
pub const PERCENT: u32 = CONDITION_FULL / 100;
/// The log warns as a thing's condition falls past each of these
/// percentages.
pub const WARN_AT: [u32; 2] = [50, 20];

/// How a thing wears and is kept going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Upkeep {
    /// The id of the structure that wears, like `"circuit_light"`. (Or
    /// give `furniture` or `cable` instead.)
    #[serde(default)]
    pub structure: Option<String>,
    /// The id of the kind of furniture that wears, like `"space_heater"`.
    #[serde(default)]
    pub furniture: Option<String>,
    /// The id of the kind of cable that wears, like `"cable"`.
    #[serde(default)]
    pub cable: Option<String>,
    /// How many days of running it takes to lose its first 1%, when new.
    /// It wears twice as fast for every tenth it has lost.
    pub days_per_percent: u32,
    /// Tool levels it takes to maintain, all of them, like
    /// `{ "SOLDER": 1 }`. Optional.
    #[serde(default)]
    pub needs: Levels,
    /// How long maintaining it takes when it's worn right out, in
    /// seconds; less the less worn it is.
    pub seconds: u32,
    /// The parts it takes to repair once it's broken (worn to 0), as well
    /// as the tools. Optional.
    #[serde(default)]
    pub repair: Vec<Use>,
}

/// What wears: a structure, a kind of furniture or a kind of cable, by id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wears<'a> {
    Structure(&'a str),
    Furniture(&'a str),
    Cable(&'a str),
}

impl Upkeep {
    /// What wears. Loading checks it names exactly one thing, so if it's
    /// neither a structure nor furniture, it's cable.
    pub fn wears(&self) -> Wears<'_> {
        match (&self.structure, &self.furniture) {
            (Some(id), _) => Wears::Structure(id),
            (None, Some(id)) => Wears::Furniture(id),
            (None, None) => Wears::Cable(self.cable.as_deref().unwrap_or_default()),
        }
    }

    fn hash_into(&self, h: &mut Fnv64) {
        for named in [&self.structure, &self.furniture, &self.cable] {
            match named {
                Some(id) => h.u8(1).str(id),
                None => h.u8(0),
            };
        }
        h.u64(u64::from(self.days_per_percent))
            .u64(u64::from(self.seconds))
            .u64(self.repair.len() as u64);
        for used in &self.repair {
            h.str(&used.item)
                .u64(u64::from(used.count))
                .str(used.tag.as_deref().unwrap_or(""));
        }
        hash_levels(&self.needs, h);
    }
}

/// Every wear entry from the files in `data/wear/`, saved as just the
/// list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WearList {
    list: Vec<Upkeep>,
}

impl WearList {
    /// Every entry, in file order.
    pub fn list(&self) -> &[Upkeep] {
        &self.list
    }

    /// How `wears` wears, if it does.
    pub fn of(&self, wears: Wears) -> Option<&Upkeep> {
        self.list.iter().find(|w| w.wears() == wears)
    }

    /// Feeds every entry into a state hash.
    pub(crate) fn hash_into(&self, h: &mut Fnv64) {
        h.u64(self.list.len() as u64);
        for wear in &self.list {
            wear.hash_into(h);
        }
    }
}

/// Everything that can be wrong with the wear files.
#[derive(Debug)]
pub enum WearError {
    File(FileError),
    /// Two entries for the same thing.
    Twice {
        name: String,
    },
    /// An entry naming a structure, furniture, cable, item, tag or quality
    /// that isn't defined: `kind` is which ("an item"), `name` what it
    /// said.
    Unknown {
        kind: &'static str,
        name: String,
    },
    /// Its `needs` names a level out of range.
    Needs {
        name: String,
        error: LevelError,
    },
    /// Fields that make no sense: naming nothing or two things, wearing in
    /// no time, taking no time to maintain, or repairing with none of
    /// something.
    Problem {
        name: String,
        problem: &'static str,
    },
}

impl fmt::Display for WearError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WearError::File(e) => write!(f, "invalid wear file {e}"),
            WearError::Twice { name } => write!(f, "wear for {name:?} is given twice"),
            WearError::Unknown { kind, name } => {
                write!(f, "wear names {name:?}, which isn't {kind}")
            }
            WearError::Needs { name, error } => write!(f, "wear for {name:?}'s needs: {error}"),
            WearError::Problem { name, problem } => write!(f, "wear for {name:?} {problem}"),
        }
    }
}

impl std::error::Error for WearError {}

/// The JSON shape of one file in `data/wear/`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct WearFile {
    /// Optional: the JSON Schema this file follows, so editors can check
    /// it as you type (`"$schema": "../schema/wear.schema.json"`).
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    wear: Vec<Upkeep>,
}

/// What wear entries may refer to.
pub(crate) struct WearRefs<'a> {
    pub qualities: &'a Qualities,
    pub materials: &'a Materials,
    pub structures: &'a Structures,
    pub furniture: &'a FurnitureTypes,
    pub cables: &'a CableTypes,
    pub items: &'a ItemTypes,
}

const NOT_ONE_THING: &str = "must name exactly one thing: a structure, furniture or cable";
const NO_DAYS: &str = "must take at least 1 day to wear 1%";
const NO_TIME: &str = "must take at least 1 second to maintain";
const REPAIRS_WITH_NONE: &str = "repairs with a count of 0 of something";

/// Parses and checks every wear file: each entry names one real thing,
/// at most once, wears and is maintained in some time, and needs real
/// tools and parts.
pub(crate) fn parse_wear(files: &[ContentFile], refs: &WearRefs) -> Result<WearList, WearError> {
    let list = read_all(files, |f: WearFile| f.wear).map_err(WearError::File)?;
    for (n, wear) in list.iter().enumerate() {
        let name = check_named(wear, refs)?;
        if list[..n].iter().any(|w| w.wears() == wear.wears()) {
            return Err(WearError::Twice { name });
        }
        check_work(wear, &name, refs)?;
        check_repair(wear, &name, refs)?;
    }
    Ok(WearList { list })
}

fn problem(name: &str, problem: &'static str) -> WearError {
    WearError::Problem {
        name: name.into(),
        problem,
    }
}

fn unknown(kind: &'static str, name: &str) -> WearError {
    WearError::Unknown {
        kind,
        name: name.into(),
    }
}

/// Checks it names exactly one thing, which exists, and returns its id.
fn check_named(wear: &Upkeep, refs: &WearRefs) -> Result<String, WearError> {
    let named = [&wear.structure, &wear.furniture, &wear.cable];
    if named.iter().filter(|n| n.is_some()).count() != 1 {
        let first = named.iter().find_map(|n| n.as_deref()).unwrap_or("nothing");
        return Err(problem(first, NOT_ONE_THING));
    }
    let (exists, kind, id) = match wear.wears() {
        Wears::Structure(id) => (refs.structures.index_of(id).is_some(), "a structure", id),
        Wears::Furniture(id) => (
            refs.furniture.index_of(id).is_some(),
            "a kind of furniture",
            id,
        ),
        Wears::Cable(id) => (refs.cables.index_of(id).is_some(), "a kind of cable", id),
    };
    match exists {
        true => Ok(id.to_string()),
        false => Err(unknown(kind, id)),
    }
}

/// Checks it wears and is maintained in some time, with real tools.
fn check_work(wear: &Upkeep, name: &str, refs: &WearRefs) -> Result<(), WearError> {
    if wear.days_per_percent == 0 {
        return Err(problem(name, NO_DAYS));
    }
    if wear.seconds == 0 {
        return Err(problem(name, NO_TIME));
    }
    refs.qualities
        .check(&wear.needs)
        .map_err(|error| WearError::Needs {
            name: name.into(),
            error,
        })
}

/// Checks every part it repairs with exists, at least once, with a real
/// tag.
fn check_repair(wear: &Upkeep, name: &str, refs: &WearRefs) -> Result<(), WearError> {
    let tags = refs.materials.tags();
    for used in &wear.repair {
        if refs.items.index_of(&used.item).is_none() {
            return Err(unknown("an item", &used.item));
        }
        if used.count == 0 {
            return Err(problem(name, REPAIRS_WITH_NONE));
        }
        if let Some(tag) = &used.tag
            && !tags.contains(&tag.as_str())
        {
            return Err(unknown("a material tag", tag));
        }
    }
    Ok(())
}

/// A condition as a whole percentage, rounded up, so only something
/// broken shows 0%.
pub fn percent(condition: u32) -> u32 {
    condition.div_ceil(PERCENT)
}

/// How much condition something that takes `days_per_percent` days to
/// lose its first 1% loses in one second of running at `condition`: its
/// rate when new, doubled for every whole tenth it has lost. At least 1,
/// so everything that wears does.
pub fn wear_per_second(days_per_percent: u32, condition: u32) -> u32 {
    let when_new = u64::from(PERCENT) / (u64::from(days_per_percent) * 86_400);
    let tenths_lost = (100 - percent(condition)) / 10;
    let rate = when_new.max(1) << tenths_lost;
    u32::try_from(rate).unwrap_or(u32::MAX)
}

/// How long maintaining something at `condition` takes, when worn right
/// out takes `seconds`: in proportion to how much it has lost, but never
/// under a tenth of that, and at least a second.
pub fn maintain_seconds(seconds: u32, condition: u32) -> u32 {
    let lost = u64::from(CONDITION_FULL - condition.min(CONDITION_FULL));
    let full = u64::from(seconds);
    let time = (full * lost).div_ceil(u64::from(CONDITION_FULL));
    let time = time.max(full / 10).max(1);
    u32::try_from(time).unwrap_or(u32::MAX)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::furniture::tests::test_furniture;
    use crate::item::tests::test_items;
    use crate::material::tests::test_materials;
    use crate::quality::tests::test_qualities;
    use crate::structure::tests::test_structures;

    /// Test wear: the `"bulb"` (1 day a percent, SCREW 1, 100 s, repaired
    /// with 1 scrap), the `"heater"` (1 day, nothing needed, 50 s), and
    /// `"cable"` (2 days, SCREW 1, 20 s, repaired with 1 scrap). The
    /// generator never wears.
    pub(crate) fn test_wear_json() -> String {
        r#"{ "wear": [
            { "structure": "bulb", "days_per_percent": 1, "needs": { "SCREW": 1 },
              "seconds": 100, "repair": [ { "item": "scrap", "count": 1 } ] },
            { "furniture": "heater", "days_per_percent": 1, "seconds": 50 },
            { "cable": "cable", "days_per_percent": 2, "needs": { "SCREW": 1 },
              "seconds": 20, "repair": [ { "item": "scrap", "count": 1 } ] }
        ] }"#
            .into()
    }

    fn parse_test(json: &str) -> Result<WearList, WearError> {
        let (qualities, materials, items) = (test_qualities(), test_materials(), test_items());
        let (structures, furniture) = (test_structures(), test_furniture());
        let cables = crate::wiring::tests::test_cables();
        let refs = WearRefs {
            qualities: &qualities,
            materials: &materials,
            structures: &structures,
            furniture: &furniture,
            cables: &cables,
            items: &items,
        };
        parse_wear(&[ContentFile::new("power.json", json)], &refs)
    }

    /// The parsed test wear, for other modules' tests.
    pub(crate) fn test_wear() -> WearList {
        parse_test(&test_wear_json()).expect("test wear is valid")
    }

    #[test]
    fn a_valid_file_loads_and_finds_each_thing() {
        let wear = test_wear();
        assert_eq!(wear.list().len(), 3);
        let bulb = wear.of(Wears::Structure("bulb")).unwrap();
        assert_eq!((bulb.days_per_percent, bulb.seconds), (1, 100));
        assert_eq!(bulb.needs.get("SCREW"), Some(&1));
        assert_eq!(bulb.repair.len(), 1);
        let heater = wear.of(Wears::Furniture("heater")).unwrap();
        assert!(heater.needs.is_empty() && heater.repair.is_empty());
        assert!(wear.of(Wears::Cable("cable")).is_some());
        assert!(wear.of(Wears::Structure("generator")).is_none());
        let none = parse_test(r#"{ "wear": [] }"#).unwrap();
        assert!(none.list().is_empty(), "a game may have nothing that wears");
    }

    /// Checks the test wear with the first `from` changed to `to` gives an
    /// error starting `expected`, for each case.
    fn check_errors(cases: &[(&str, &str, &str)]) {
        let json = test_wear_json();
        for &(from, to, expected) in cases {
            assert!(json.contains(from), "{from}");
            let error = parse_test(&json.replacen(from, to, 1))
                .unwrap_err()
                .to_string();
            assert!(error.starts_with(expected), "{error}");
        }
    }

    #[test]
    fn mistakes_in_the_file_or_its_fields_are_errors_naming_them() {
        check_errors(&[
            (
                "\"seconds\": 50",
                "\"second\": 50",
                "invalid wear file power.json",
            ),
            (
                "\"furniture\": \"heater\"",
                "\"structure\": \"bulb\"",
                "wear for \"bulb\" is given twice",
            ),
            (
                "\"furniture\": \"heater\",",
                "",
                "wear for \"nothing\" must name exactly one",
            ),
            (
                "\"furniture\": \"heater\",",
                "\"furniture\": \"heater\", \"cable\": \"cable\",",
                "wear for \"heater\" must name exactly one",
            ),
            (
                "\"structure\": \"bulb\"",
                "\"structure\": \"bulbs\"",
                "wear names \"bulbs\", which isn't a structure",
            ),
            (
                "\"furniture\": \"heater\"",
                "\"furniture\": \"heaters\"",
                "wear names \"heaters\", which isn't a kind of furniture",
            ),
            (
                "\"cable\": \"cable\"",
                "\"cable\": \"rope\"",
                "wear names \"rope\", which isn't a kind of cable",
            ),
        ]);
    }

    #[test]
    fn values_out_of_range_and_unknown_tools_and_parts_are_errors() {
        check_errors(&[
            (
                "\"days_per_percent\": 1",
                "\"days_per_percent\": 0",
                "wear for \"bulb\" must take at least 1 day",
            ),
            (
                "\"seconds\": 100",
                "\"seconds\": 0",
                "wear for \"bulb\" must take at least 1 second",
            ),
            ("\"SCREW\": 1", "\"GLUE\": 1", "wear for \"bulb\"'s needs"),
            (
                "\"item\": \"scrap\"",
                "\"item\": \"glue\"",
                "wear names \"glue\", which isn't an item",
            ),
            (
                "\"count\": 1",
                "\"count\": 0",
                "wear for \"bulb\" repairs with a count of 0",
            ),
            (
                "\"count\": 1 }",
                "\"count\": 1, \"tag\": \"shiny\" }",
                "wear names \"shiny\", which isn't a material tag",
            ),
        ]);
    }

    #[test]
    fn condition_shows_as_a_percentage_rounded_up() {
        assert_eq!(percent(CONDITION_FULL), 100);
        assert_eq!(percent(CONDITION_FULL - 1), 100);
        assert_eq!(percent(PERCENT * 20), 20);
        assert_eq!(percent(1), 1, "only broken shows 0%");
        assert_eq!(percent(0), 0);
    }

    #[test]
    fn wear_doubles_for_every_tenth_lost() {
        let new = wear_per_second(1, CONDITION_FULL);
        assert_eq!(new, PERCENT / 86_400, "1% a day");
        assert_eq!(wear_per_second(1, PERCENT * 85), new * 2);
        assert_eq!(wear_per_second(1, PERCENT * 20), new << 8);
        // From 20%, gone within a couple of hours.
        let hours = u64::from(PERCENT * 20) / u64::from(new << 8) / 3600;
        assert!(hours <= 2, "{hours} h");
        assert_eq!(wear_per_second(u32::MAX, CONDITION_FULL), 1, "always some");
    }

    #[test]
    fn maintaining_takes_longer_the_more_worn_it_is() {
        assert_eq!(maintain_seconds(100, 0), 100);
        assert_eq!(maintain_seconds(100, PERCENT * 50), 50);
        assert_eq!(
            maintain_seconds(100, PERCENT * 99),
            10,
            "never under a tenth"
        );
        assert_eq!(maintain_seconds(5, CONDITION_FULL), 1, "at least a second");
    }

    #[test]
    fn every_field_is_part_of_the_hash() {
        let hash = |w: &Upkeep| {
            let mut h = Fnv64::new();
            w.hash_into(&mut h);
            h.finish()
        };
        let base = test_wear().list()[0].clone();
        let changes: [fn(&mut Upkeep); 6] = [
            |w| w.structure = None,
            |w| w.cable = Some("cable".into()),
            |w| w.days_per_percent += 1,
            |w| w.seconds += 1,
            |w| w.repair.clear(),
            |w| w.needs.clear(),
        ];
        for change in changes {
            let mut changed = base.clone();
            change(&mut changed);
            assert_ne!(hash(&base), hash(&changed));
        }
        let mut furniture = base.clone();
        furniture.furniture = Some("x".into());
        assert_ne!(hash(&base), hash(&furniture));
    }
}
