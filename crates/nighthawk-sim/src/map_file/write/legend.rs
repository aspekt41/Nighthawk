//! Choosing a character for each different kind of tile, as a map's
//! legend does.
//!
//! Two tiles get the same character when everything a legend entry says
//! about them is the same: the structure and its material, the items on
//! the floor, and the furniture with what's in it. Given an older copy of
//! the map (`--like`), every entry it already had keeps its character, so
//! an edited map's text changes only where the ship did.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;

use super::items::{Spec, push};
use crate::content::Content;
use crate::map_file::{LegendEntry, place};

/// Everything a legend entry says about a tile.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub structure: String,
    /// `None` when it's the structure's own material.
    pub material: Option<String>,
    pub items: Vec<Spec>,
    pub furniture: Option<String>,
    pub turned: bool,
    pub contents: Vec<Spec>,
}

impl Key {
    /// Just a structure, of its own material.
    pub fn plain(structure: &str) -> Key {
        Key {
            structure: structure.to_string(),
            material: None,
            items: Vec::new(),
            furniture: None,
            turned: false,
            contents: Vec::new(),
        }
    }

    /// The character content gives the most visible thing on the tile,
    /// tried first for a new entry.
    fn natural_glyph(&self, content: &Content) -> Option<char> {
        if let Some(f) = &self.furniture {
            return content
                .furniture()
                .iter()
                .find(|k| &k.id == f)
                .map(|k| k.glyph);
        }
        if let Some(spec) = self.items.last() {
            let mut kinds = content.item_types().iter();
            return kinds.find(|k| k.id == spec.item).map(|k| k.glyph);
        }
        let mut kinds = content.structures().iter();
        kinds.find(|k| k.id == self.structure).map(|k| k.glyph)
    }
}

/// A JSON object's entries in the order the file wrote them. (`serde_json`
/// sorts an object's keys unless told otherwise, which would shuffle an
/// author's carefully ordered legend.)
#[derive(Debug, Default)]
pub struct Ordered(pub Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(InOrder)
    }
}

/// A visitor is serde's way of being told what the JSON holds, one piece
/// at a time; this one only accepts an object, and keeps its order.
struct InOrder;

impl<'de> Visitor<'de> for InOrder {
    type Value = Ordered;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = map.next_entry()? {
            entries.push(entry);
        }
        Ok(Ordered(entries))
    }
}

/// The parts of an older copy of the map that a new copy keeps.
#[derive(Debug, Default, Deserialize)]
pub struct Like {
    #[serde(rename = "$schema", default)]
    schema: Option<String>,
    #[serde(default)]
    legend: Ordered,
    #[serde(default)]
    wiring_legend: Ordered,
    #[serde(default)]
    furniture_legend: Ordered,
    #[serde(default)]
    outside: Option<String>,
    #[serde(default)]
    decks: Vec<LikeDeck>,
}

impl Like {
    /// The schema the older map named, or the usual one.
    pub fn schema(&self) -> &str {
        self.schema
            .as_deref()
            .unwrap_or("../schema/map.schema.json")
    }

    /// The older map's `outside` structure, as the key of a tile of it, if
    /// it named one that exists.
    pub fn outside(&self, content: &Content) -> Option<Key> {
        let id = self.outside.as_deref()?;
        content.structure_index(id)?;
        Some(Key::plain(id))
    }

    /// Whether the older map draws its furniture on a layer of its own.
    pub fn is_layered(&self) -> bool {
        !self.furniture_legend.0.is_empty()
    }

    /// The older map's furniture legend, leaving out any entry that isn't
    /// one character and real furniture. A map not yet in layers has
    /// none, so its `rows` legends lend theirs: the character each kind of
    /// furniture was first drawn with (`K` for a locker, say).
    pub fn furniture(&self, content: &Content) -> Vec<(char, (String, bool))> {
        let mut legend: Vec<(char, (String, bool))> = Vec::new();
        let rows = std::iter::once(&self.legend).chain(self.decks.iter().map(|d| &d.legend));
        let sources =
            std::iter::once(&self.furniture_legend).chain(rows.filter(|_| !self.is_layered()));
        for (c, v) in sources.flat_map(|o| o.0.iter()) {
            let Some(entry) = furniture_entry(c, v, content) else {
                continue;
            };
            if legend.iter().all(|(g, d)| *g != entry.0 && *d != entry.1) {
                legend.push(entry);
            }
        }
        legend
    }

    /// The older map's wiring legend, as `(character, cable id)` pairs,
    /// leaving out any entry that isn't one character and an id.
    pub fn wiring(&self) -> Vec<(char, String)> {
        let entries = self.wiring_legend.0.iter();
        entries
            .filter_map(|(c, v)| Some((one_char(c)?, v.as_str()?.to_string())))
            .collect()
    }
}

/// A furniture legend entry (`"locker"`, or `{ "furniture": "bunk",
/// "turned": true }`), or a `rows` legend entry that stands furniture,
/// as its character and what it draws, if the furniture is real.
fn furniture_entry(c: &str, v: &Value, content: &Content) -> Option<(char, (String, bool))> {
    let (id, turned) = match v {
        Value::String(id) => (id.clone(), false),
        _ => (
            v.get("furniture")?.as_str()?.to_string(),
            v.get("turned") == Some(&Value::Bool(true)),
        ),
    };
    content.furniture_index(&id)?;
    Some((one_char(c).filter(|&c| c != ' ' && c != '@')?, (id, turned)))
}

/// The one character a legend key is, if it's exactly one.
fn one_char(key: &str) -> Option<char> {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    }
}

#[derive(Debug, Default, Deserialize)]
struct LikeDeck {
    #[serde(default)]
    legend: Ordered,
}

/// A legend: each character and what it means, in order.
pub type Legend = Vec<(char, Key)>;

/// The legends a map file needs: one shared by every deck, and each
/// deck's own, plus the character each deck draws each key with.
#[derive(Debug, Default)]
pub struct Legends {
    pub shared: Legend,
    pub decks: Vec<Legend>,
    pub glyphs: Vec<HashMap<Key, char>>,
}

/// Reads one legend entry back into a key, as the map loader would, or
/// `None` if the loader wouldn't accept it (so a bad entry in an older
/// text is never copied into a new one).
pub fn key_from_json(entry: &Value, content: &Content) -> Option<Key> {
    let parsed: LegendEntry = serde_json::from_value(entry.clone()).ok()?;
    place('?', &parsed, content).ok()?;
    if let Some(id) = entry.as_str() {
        return Some(Key::plain(id));
    }
    let object = entry.as_object()?;
    let text = |name: &str| object.get(name).and_then(Value::as_str).map(str::to_string);
    let structure = text("structure")?;
    let own = content.structures().iter().find(|s| s.id == structure)?;
    let mut key = Key::plain(&structure);
    key.material = text("material").filter(|m| *m != own.material);
    key.items = specs_from_json(object.get("items"), content)?;
    key.furniture = text("furniture");
    key.turned = object.get("turned").and_then(Value::as_bool) == Some(true);
    key.contents = specs_from_json(object.get("contents"), content)?;
    Some(key)
}

/// An item list from a file, tidied as the database's are: own materials
/// left out, and runs of the same thing joined into one count.
fn specs_from_json(list: Option<&Value>, content: &Content) -> Option<Vec<Spec>> {
    let mut specs = Vec::new();
    for entry in list.map_or(&[][..], |l| l.as_array().map_or(&[][..], Vec::as_slice)) {
        let item = entry.get("item")?.as_str()?.to_string();
        let own = content.item_types().iter().find(|t| t.id == item)?;
        let material = entry.get("material").and_then(Value::as_str);
        let count = entry.get("count").and_then(Value::as_u64).unwrap_or(1);
        // A cell or canister is full unless the map says otherwise, so
        // saying 100 is the same as saying nothing.
        let charged = own.cell.is_some() || own.canister.is_some();
        let charge = entry.get("charge_percent").and_then(Value::as_u64);
        let charge = charge.filter(|&p| !(charged && p == 100));
        let spec = Spec {
            material: material.filter(|m| *m != own.material).map(str::to_string),
            item,
            count: u32::try_from(count).ok()?,
            charge_percent: charge.map(u8::try_from).transpose().ok()?,
        };
        push(&mut specs, spec);
    }
    Some(specs)
}

/// Characters for new legend entries, when the natural one is taken.
/// (Also used for new wiring legend entries.)
pub fn pool() -> impl Iterator<Item = char> {
    let ascii = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let marks = "!$%&*+,-./:;<=>?^_`|~'#()[]{}";
    // After those, letters with accents and Greek: hundreds more.
    let more = ('À'..='ɏ').chain('Α'..='ω').filter(|c| c.is_alphabetic());
    ascii.chars().chain(marks.chars()).chain(more)
}

/// A legend from an older map file, as `(character, key)` pairs.
fn like_legend(entries: &Ordered, content: &Content) -> Legend {
    let entries = entries.0.iter().filter_map(|(glyph, entry)| {
        let c = one_char(glyph).filter(|&c| c != '@')?;
        Some((c, key_from_json(entry, content)?))
    });
    entries.collect()
}

/// Gives every key each deck uses a character: the one `like` gave it on
/// that deck, or in its shared legend, or a new one no other entry uses.
/// `used` lists each deck's keys in the order they first appear.
pub fn choose(used: &[Vec<Key>], like: &Like, content: &Content) -> Legends {
    let shared = like_legend(&like.legend, content);
    let decks: Vec<Legend> = (0..used.len())
        .map(|z| {
            like.decks
                .get(z)
                .map_or_else(Vec::new, |d| like_legend(&d.legend, content))
        })
        .collect();
    let mut chooser = Chooser::new(&shared, &decks, content);
    let glyphs: Vec<HashMap<Key, char>> = used
        .iter()
        .zip(&decks)
        .map(|(keys, own)| chooser.deck(keys, own))
        .collect();
    let out_decks = glyphs
        .iter()
        .zip(&decks)
        .map(|(chosen, own)| deck_legend(chosen, own))
        .collect();
    // Entries no deck draws with are left out, so a legend only ever says
    // what its map has.
    let drawn: HashSet<(char, &Key)> = glyphs.iter().flatten().map(|(k, c)| (*c, k)).collect();
    let shared = chooser
        .shared
        .iter()
        .filter(|(c, k)| drawn.contains(&(*c, k)));
    let shared = shared.cloned().collect();
    Legends {
        shared,
        decks: out_decks,
        glyphs,
    }
}

/// Picks characters, remembering which are taken anywhere.
struct Chooser<'a> {
    content: &'a Content,
    /// The shared legend as it will be written: `like`'s, then new entries.
    shared: Legend,
    /// Every character any legend already uses, so a new one is new.
    taken: HashSet<char>,
}

impl<'a> Chooser<'a> {
    fn new(shared: &Legend, decks: &[Legend], content: &'a Content) -> Self {
        let mut taken: HashSet<char> = ['@', ' '].into();
        taken.extend(shared.iter().chain(decks.iter().flatten()).map(|(c, _)| *c));
        Chooser {
            content,
            shared: shared.clone(),
            taken,
        }
    }

    /// The characters deck `own`'s keys are drawn with. Keys its own
    /// legend names come first, then the shared legend's, then new ones,
    /// so a clash always leaves the more specific choice in place.
    fn deck(&mut self, keys: &[Key], own: &Legend) -> HashMap<Key, char> {
        let mut chosen: HashMap<Key, char> = HashMap::new();
        let mut on_deck: HashSet<char> = HashSet::new();
        let found = |legend: &Legend, key: &Key| legend.iter().find(|(_, k)| k == key).map(|e| e.0);
        let mut pick = |key: &Key, glyph: Option<char>, chosen: &mut HashMap<Key, char>| {
            if let Some(c) = glyph.filter(|c| !chosen.contains_key(key) && on_deck.insert(*c)) {
                chosen.insert(key.clone(), c);
            }
        };
        for key in keys {
            pick(key, found(own, key), &mut chosen);
        }
        for key in keys {
            pick(key, found(&self.shared, key), &mut chosen);
        }
        for key in keys {
            if !chosen.contains_key(key) {
                let c = self.fresh(key);
                pick(key, Some(c), &mut chosen);
            }
        }
        chosen
    }

    /// A character no legend uses yet, added to the shared legend.
    fn fresh(&mut self, key: &Key) -> char {
        let natural = key.natural_glyph(self.content);
        let c = natural
            .into_iter()
            .chain(pool())
            .find(|c| !self.taken.contains(c))
            .expect("there are hundreds of characters to choose from");
        self.taken.insert(c);
        self.shared.push((c, key.clone()));
        c
    }
}

/// A deck's own legend: `like`'s entries for the deck that it still
/// draws with. (Every key this deck draws got its character from its own
/// legend, which this keeps, or from the shared one, so nothing else is
/// needed.)
fn deck_legend(chosen: &HashMap<Key, char>, own: &Legend) -> Legend {
    let used = |(c, k): &&(char, Key)| chosen.get(k) == Some(c);
    own.iter().filter(used).cloned().collect()
}
