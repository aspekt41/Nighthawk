//! Furniture: things that stand on the floor (decision D53).
//!
//! Furniture is its own layer, on top of a tile's structure: a stasis
//! chamber stands on deck plating, and the deck plating is still there
//! underneath. Kinds of furniture are content, loaded from
//! `data/furniture/*.json`. A *piece* of furniture is one of those kinds
//! placed somewhere in the world, and it can cover more than one tile: a
//! stasis chamber is two tiles long. However many tiles it covers, a piece
//! is one thing, stored once, with its top-left tile and whether it's
//! turned a quarter (which swaps its width and height).
//!
//! What furniture does in the simulation is a couple of named properties,
//! like a structure's: whether you can walk through it (chairs, yes; a
//! bed, no) and whether it hides what's behind it (a locker does). Air
//! always flows past furniture.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::content::{ContentFile, FileError, first_duplicate, read_all};
use crate::hash::Fnv64;
use crate::item::Item;
use crate::map::{Map, Tile};
use crate::material::{Colour, Materials};
use crate::pos::Pos;

/// The longest side a piece of furniture may have, in tiles.
pub const MAX_FURNITURE_SIDE: u8 = 4;

/// One kind of furniture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FurnitureType {
    /// How maps refer to it, like `"stasis_chamber"`.
    pub id: String,
    /// How it's shown to the player, like "stasis chamber".
    pub name: String,
    /// A sentence or two for look mode.
    pub description: String,
    /// The character the map draws on every tile it covers.
    pub glyph: char,
    /// The id of the material it's mostly made of.
    pub material: String,
    /// Optional: the colour to draw it in, instead of its material's.
    #[serde(default)]
    pub colour: Option<Colour>,
    /// Its width and height in tiles, from 1 to 4, as it stands unturned:
    /// `[2, 1]` is two tiles across and one down. Optional: `[1, 1]`.
    #[serde(default = "one_tile")]
    pub size: [u8; 2],
    /// You can walk through it, like a chair. Optional: it's in the way.
    #[serde(default)]
    pub walkable: bool,
    /// It's tall enough to hide what's behind it, like a locker.
    /// Optional: you can see over it.
    #[serde(default)]
    pub blocks_sight: bool,
    /// How much it holds, in millilitres, if it's a container like a
    /// locker. Optional: it holds nothing.
    #[serde(default)]
    pub holds_ml: u32,
    /// If it charges power cells put in it (like the charging port in your
    /// stasis chamber), how fast, in watts: it fills the first cell inside
    /// that isn't full, on its own or in a tool (decision D59). Optional:
    /// it charges nothing. Only a container can charge.
    #[serde(default)]
    pub charges_w: u32,
    /// Whether it revives you: after blacking out, you come to beside the
    /// first piece that does, like your own stasis chamber (decision D63).
    /// Optional: it doesn't.
    #[serde(default)]
    pub revives: bool,
    /// If it refills oxygen canisters (like the emergency air line in your
    /// stasis chamber), how fast, in millilitres a second (decision D69):
    /// the first canister inside it that isn't full, on its own or in a
    /// suit, and the canister of a sealed suit you wear while you stand
    /// beside it. Optional: it refills nothing.
    #[serde(default)]
    pub refills_ml_per_s: u32,
    /// If it's a workbench, how fast crafts go while it's within reach,
    /// as a percentage of their normal speed (decision D71): 200 makes
    /// them twice as fast, so they take half the time. From 101 to 1000.
    /// Optional: it doesn't help.
    #[serde(default)]
    pub crafting_speed_percent: u32,
    /// If it's a battery bank (D78), how much it stores, in kJ: it charges
    /// from a surplus on the network of the cable under it and covers a
    /// shortfall. Only with `battery_w`. Optional: it stores nothing.
    #[serde(default)]
    pub stores_kj: u32,
    /// How fast a battery bank charges or discharges, in watts at most.
    /// Only with `stores_kj`. Optional: 0.
    #[serde(default)]
    pub battery_w: u32,
    /// If it's a hand crank (D78), the watts it puts into the network of
    /// the cable under it while someone cranks it (the `crank` effect).
    /// Optional: it isn't one.
    #[serde(default)]
    pub crank_w: u32,
    /// The watts it draws from the network of the cable under it: it's a
    /// machine, like a heater (D79). Every watt it draws becomes heat in
    /// the air of its tile. Optional: 0, it needs no power.
    #[serde(default)]
    pub draws_w: u32,
    /// How much it matters, for a machine: when its network can't power
    /// everything, the lowest priority switches off first (D78).
    /// Optional: 5.
    #[serde(default = "middling")]
    pub priority: u8,
    /// While it has power, how many pascals of CO₂ in the air of its tile
    /// it turns back into O₂ each second, like an oxygen scrubber (D79).
    /// Only with `draws_w`. Optional: 0.
    #[serde(default)]
    pub scrubs_pa_per_s: u32,
    /// A thermostat: it draws power only while the air of its tile is
    /// colder than this, in whole °C, like a heater (D79). Only with
    /// `draws_w`. Optional: it always draws.
    #[serde(default)]
    pub thermostat_celsius: Option<i32>,
    /// It's a bed, like a bunk: sleeping beside one sleeps off sleep
    /// pressure faster than sleeping on the floor (D80). Optional: it isn't.
    #[serde(default)]
    pub bed: bool,
}

/// The default `priority`. Serde's `default = "..."` names a function.
fn middling() -> u8 {
    5
}

/// The most a workbench may speed crafts up, as a percentage: ten times.
pub const MAX_CRAFTING_SPEED_PERCENT: u32 = 1000;

/// The default size: one tile. Serde's `default = "..."` names a function.
fn one_tile() -> [u8; 2] {
    [1, 1]
}

impl FurnitureType {
    /// Its width and height in tiles, turned a quarter or not.
    pub fn footprint(&self, turned: bool) -> (i32, i32) {
        let [w, h] = self.size.map(i32::from);
        if turned { (h, w) } else { (w, h) }
    }

    /// Feeds everything about it into a state hash.
    fn hash_into(&self, h: &mut Fnv64) {
        h.str(&self.id).str(&self.name).str(&self.description);
        h.u64(u64::from(self.glyph))
            .str(&self.material)
            .u64(self.colour.map_or(u64::MAX, |c| u64::from(c.hash_id())))
            .u8(self.size[0])
            .u8(self.size[1])
            .u8(u8::from(self.walkable))
            .u8(u8::from(self.blocks_sight))
            .u64(u64::from(self.holds_ml))
            .u64(u64::from(self.charges_w))
            .u8(u8::from(self.revives))
            .u64(u64::from(self.refills_ml_per_s))
            .u64(u64::from(self.crafting_speed_percent))
            .u64(u64::from(self.stores_kj))
            .u64(u64::from(self.battery_w))
            .u64(u64::from(self.crank_w))
            .u64(u64::from(self.draws_w))
            .u8(self.priority)
            .u64(u64::from(self.scrubs_pa_per_s));
        match self.thermostat_celsius {
            Some(c) => h.u8(1).i32(c),
            None => h.u8(0),
        };
        h.u8(u8::from(self.bed));
    }

    /// How much it stores, in joules: 0 unless it's a battery bank.
    pub fn capacity_j(&self) -> u64 {
        u64::from(self.stores_kj) * 1000
    }
}

/// Every kind of furniture from the files in `data/furniture/`, saved as
/// just the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FurnitureTypes {
    list: Vec<FurnitureType>,
}

impl FurnitureTypes {
    /// Every kind, in file order. A piece's `kind` is an index into this.
    pub fn list(&self) -> &[FurnitureType] {
        &self.list
    }

    /// The index of the kind with this `id`, if there is one.
    pub fn index_of(&self, id: &str) -> Option<u16> {
        let i = self.list.iter().position(|f| f.id == id)?;
        Some(u16::try_from(i).expect("furniture count was checked on load"))
    }

    /// Feeds every kind into a state hash.
    pub(crate) fn hash_into(&self, h: &mut Fnv64) {
        h.u64(self.list.len() as u64);
        for kind in &self.list {
            kind.hash_into(h);
        }
    }
}

/// Everything that can be wrong with the furniture files.
#[derive(Debug)]
pub enum FurnitureError {
    /// A file that isn't valid JSON, or has the wrong shape.
    File(FileError),
    TooMany {
        count: usize,
    },
    DuplicateId {
        id: String,
    },
    /// Furniture made of a material that isn't defined.
    UnknownMaterial {
        furniture: String,
        material: String,
    },
    /// A side of 0, or longer than [`MAX_FURNITURE_SIDE`].
    BadSize {
        furniture: String,
    },
    /// It charges cells but holds nothing to charge.
    ChargerHoldsNothing {
        furniture: String,
    },
    /// A workbench that wouldn't speed crafts up, or speeds them up more
    /// than [`MAX_CRAFTING_SPEED_PERCENT`].
    BadCraftingSpeed {
        furniture: String,
    },
    /// A battery with a capacity and no rate, or a rate and no capacity.
    HalfABattery {
        furniture: String,
    },
    /// A scrubber or thermostat on something that draws no power, or a
    /// crank that also draws it.
    PowerMismatch {
        furniture: String,
    },
}

impl fmt::Display for FurnitureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FurnitureError::File(e) => write!(f, "invalid furniture file {e}"),
            FurnitureError::TooMany { count } => write!(
                f,
                "{count} kinds of furniture is too many; the most is {}",
                u16::MAX
            ),
            FurnitureError::DuplicateId { id } => write!(f, "furniture {id:?} is defined twice"),
            FurnitureError::UnknownMaterial {
                furniture,
                material,
            } => write!(
                f,
                "furniture {furniture:?} is made of {material:?}, which isn't a material"
            ),
            FurnitureError::BadSize { furniture } => write!(
                f,
                "furniture {furniture:?} needs a size from 1 to {MAX_FURNITURE_SIDE} tiles each way"
            ),
            FurnitureError::ChargerHoldsNothing { furniture } => write!(
                f,
                "furniture {furniture:?} charges cells, so it needs a holds_ml to put them in"
            ),
            FurnitureError::BadCraftingSpeed { furniture } => write!(
                f,
                "furniture {furniture:?} needs a crafting_speed_percent from 101 to \
                 {MAX_CRAFTING_SPEED_PERCENT}, or none"
            ),
            FurnitureError::HalfABattery { furniture } => write!(
                f,
                "furniture {furniture:?} is a battery, so it needs both stores_kj and battery_w"
            ),
            FurnitureError::PowerMismatch { furniture } => write!(
                f,
                "furniture {furniture:?}: scrubs_pa_per_s and thermostat_celsius need draws_w, \
                 and a crank can't draw power"
            ),
        }
    }
}

impl std::error::Error for FurnitureError {}

/// The JSON shape of one file in `data/furniture/`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FurnitureFile {
    /// Optional: the JSON Schema this file follows, so editors can check
    /// it as you type (`"$schema": "../schema/furniture.schema.json"`).
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    furniture: Vec<FurnitureType>,
}

/// Parses and checks every furniture file. Each kind's material must be
/// one of `materials`. A game may have no furniture at all.
pub(crate) fn parse_furniture(
    files: &[ContentFile],
    materials: &Materials,
) -> Result<FurnitureTypes, FurnitureError> {
    let list = read_all(files, |f: FurnitureFile| f.furniture).map_err(FurnitureError::File)?;
    check_list(&list)?;
    list.iter().try_for_each(|f| check_one(f, materials))?;
    Ok(FurnitureTypes { list })
}

/// Checks the whole list: not too many to number, and no id twice.
fn check_list(list: &[FurnitureType]) -> Result<(), FurnitureError> {
    if u16::try_from(list.len()).is_err() {
        return Err(FurnitureError::TooMany { count: list.len() });
    }
    match first_duplicate(list.iter().map(|f| f.id.as_str())) {
        Some(id) => Err(FurnitureError::DuplicateId { id: id.into() }),
        None => Ok(()),
    }
}

fn check_one(kind: &FurnitureType, materials: &Materials) -> Result<(), FurnitureError> {
    if materials.index_of(&kind.material).is_none() {
        return Err(FurnitureError::UnknownMaterial {
            furniture: kind.id.clone(),
            material: kind.material.clone(),
        });
    }
    if !kind
        .size
        .iter()
        .all(|&side| (1..=MAX_FURNITURE_SIDE).contains(&side))
    {
        return Err(FurnitureError::BadSize {
            furniture: kind.id.clone(),
        });
    }
    if kind.charges_w > 0 && kind.holds_ml == 0 {
        return Err(FurnitureError::ChargerHoldsNothing {
            furniture: kind.id.clone(),
        });
    }
    // `and_then` runs the second check only if the first passed.
    check_battery(kind).and_then(|()| check_crafting_speed(kind))
}

/// A battery needs both a capacity and a rate, or neither; a scrubber or a
/// thermostat needs power; a crank supplies it, so it can't draw any.
fn check_battery(kind: &FurnitureType) -> Result<(), FurnitureError> {
    let furniture = kind.id.clone();
    if (kind.stores_kj > 0) != (kind.battery_w > 0) {
        return Err(FurnitureError::HalfABattery { furniture });
    }
    let needs_power = kind.scrubs_pa_per_s > 0 || kind.thermostat_celsius.is_some();
    let mismatch = (needs_power && kind.draws_w == 0) || (kind.crank_w > 0 && kind.draws_w > 0);
    match mismatch {
        true => Err(FurnitureError::PowerMismatch { furniture }),
        false => Ok(()),
    }
}

/// A workbench must speed crafts up (0 means it isn't one), and by no
/// more than ten times.
fn check_crafting_speed(kind: &FurnitureType) -> Result<(), FurnitureError> {
    let speed = kind.crafting_speed_percent;
    if speed == 0 || (101..=MAX_CRAFTING_SPEED_PERCENT).contains(&speed) {
        return Ok(());
    }
    Err(FurnitureError::BadCraftingSpeed {
        furniture: kind.id.clone(),
    })
}

/// A piece of furniture in the world.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    /// Which kind of furniture it is, by number in the world's content.
    pub kind: u16,
    /// What it's made of, by number in the world's content.
    pub material: u16,
    /// Its top-left tile.
    pub at: Pos,
    /// Turned a quarter, so its width and height are swapped.
    pub turned: bool,
    /// What's inside it, if it's a container.
    pub contents: Vec<Item>,
    /// The energy it holds, in joules, if it's a battery bank (D78).
    pub stored_j: u64,
    /// Its condition (D89): from [`crate::CONDITION_FULL`] down to 0,
    /// broken. Only furniture whose content says it wears ever changes.
    pub condition: u32,
}

impl Piece {
    /// Every tile it covers, row by row, given its kind.
    ///
    /// `+ use<>` says the iterator borrows nothing: it only holds copies
    /// of numbers, so callers can keep it while changing the piece.
    pub fn tiles(&self, kind: &FurnitureType) -> impl Iterator<Item = Pos> + use<> {
        let (w, h) = kind.footprint(self.turned);
        let Pos { x, y, z } = self.at;
        (0..h).flat_map(move |dy| (0..w).map(move |dx| Pos::new(x + dx, y + dy, z)))
    }

    fn hash_into(&self, h: &mut Fnv64) {
        h.u64(u64::from(self.kind))
            .u64(u64::from(self.material))
            .i32(self.at.x)
            .i32(self.at.y)
            .i32(self.at.z)
            .u8(u8::from(self.turned))
            .u64(self.stored_j)
            .u64(u64::from(self.condition))
            .u64(self.contents.len() as u64);
        for item in &self.contents {
            item.hash_into(h);
        }
    }
}

/// Marks the tiles `piece` covers in `covered` (one flag per tile of
/// `map`): each must be a walkable tile that no other piece has claimed.
fn claim(
    map: &Map,
    piece: &Piece,
    kind: &FurnitureType,
    covered: &mut [bool],
) -> Result<(), String> {
    for p in piece.tiles(kind) {
        let on_floor = map.get(p).is_some_and(Tile::is_walkable);
        let i = map
            .index_of(p)
            .filter(|_| on_floor)
            .ok_or_else(|| format!("the {} at {:?} isn't on the floor", kind.name, piece.at))?;
        // `mem::replace` sets the flag and hands back what it was.
        if std::mem::replace(&mut covered[i], true) {
            return Err(format!("two pieces of furniture cover {p:?}"));
        }
    }
    Ok(())
}

/// Marks a tile no piece covers, in [`Furnishings`]' per-tile list.
const NO_PIECE: u32 = u32::MAX;

/// All the furniture in the world: each piece once, and for every tile,
/// which piece covers it (if any), so looking one up is quick.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Furnishings {
    pieces: Vec<Piece>,
    /// For each tile, in map order, the index of the piece covering it, or
    /// [`NO_PIECE`]. Not saved: worked out again from `pieces` on load.
    #[serde(skip)]
    cover: Vec<u32>,
}

impl Furnishings {
    /// `pieces` placed on `map`. Pieces that don't fit are ignored here;
    /// [`Furnishings::check`] reports them.
    pub(crate) fn new(pieces: Vec<Piece>, map: &Map, kinds: &[FurnitureType]) -> Self {
        let mut furnishings = Furnishings {
            pieces,
            cover: Vec::new(),
        };
        furnishings.rebuild(map, kinds);
        furnishings
    }

    /// Works out which piece covers each tile again: after loading, or
    /// after pieces come or go.
    pub(crate) fn rebuild(&mut self, map: &Map, kinds: &[FurnitureType]) {
        // Every (tile, piece number) pair, worked out first as one flat
        // list. `zip(0..)` numbers the pieces; `flatten` turns "the tiles
        // of a known kind, or nothing" into just the tiles.
        let covering: Vec<(usize, u32)> = self
            .pieces
            .iter()
            .zip(0..)
            .flat_map(|(piece, number)| {
                let kind = kinds.get(usize::from(piece.kind));
                let tiles = kind.map(|k| piece.tiles(k)).into_iter().flatten();
                tiles
                    .filter_map(|p| map.index_of(p))
                    .map(move |t| (t, number))
            })
            .collect();
        self.cover = vec![NO_PIECE; map.tile_count()];
        for (t, number) in covering {
            self.cover[t] = number;
        }
    }

    /// Every piece, in the order they were placed.
    pub(crate) fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// Every piece, to change what's inside them. (Moving one would need
    /// [`Furnishings::rebuild`] after.)
    pub(crate) fn pieces_mut(&mut self) -> &mut [Piece] {
        &mut self.pieces
    }

    /// The piece covering the tile at `p`, if any.
    pub(crate) fn at(&self, map: &Map, p: Pos) -> Option<&Piece> {
        self.pieces.get(self.number_at(map, p)?)
    }

    /// The piece covering the tile at `p`, if any, to change.
    pub(crate) fn at_mut(&mut self, map: &Map, p: Pos) -> Option<&mut Piece> {
        let i = self.number_at(map, p)?;
        self.pieces.get_mut(i)
    }

    /// Takes away the piece covering the tile at `p`, if there is one, and
    /// hands it back.
    pub(crate) fn remove_at(
        &mut self,
        map: &Map,
        p: Pos,
        kinds: &[FurnitureType],
    ) -> Option<Piece> {
        let i = self.number_at(map, p)?;
        let piece = self.pieces.remove(i);
        self.rebuild(map, kinds);
        Some(piece)
    }

    /// Adds `piece`, which the caller has checked fits where it stands.
    pub(crate) fn add(&mut self, piece: Piece, map: &Map, kinds: &[FurnitureType]) {
        self.pieces.push(piece);
        self.rebuild(map, kinds);
    }

    /// The place in `pieces` of the piece covering the tile at `p`.
    pub(crate) fn number_at(&self, map: &Map, p: Pos) -> Option<usize> {
        let i = *self.cover.get(map.index_of(p)?)?;
        usize::try_from(i).ok().filter(|_| i != NO_PIECE)
    }

    /// Piece number `number` (its place in the order they were placed),
    /// to change.
    pub(crate) fn number_mut(&mut self, number: usize) -> Option<&mut Piece> {
        self.pieces.get_mut(number)
    }

    /// Checks loaded furniture makes sense: every piece is a known kind
    /// and material, lies wholly on walkable tiles of the map, and covers
    /// no tile another piece does.
    pub(crate) fn check(
        &self,
        map: &Map,
        kinds: &[FurnitureType],
        materials: usize,
    ) -> Result<(), String> {
        let mut covered = vec![false; map.tile_count()];
        for piece in &self.pieces {
            let kind = kinds
                .get(usize::from(piece.kind))
                .ok_or_else(|| format!("furniture at {:?} is of an unknown kind", piece.at))?;
            if usize::from(piece.material) >= materials {
                return Err(format!(
                    "the {} at {:?} is made of an unknown material",
                    kind.name, piece.at
                ));
            }
            if piece.condition > crate::wear::CONDITION_FULL {
                return Err(format!(
                    "the {} at {:?} is in better than new condition",
                    kind.name, piece.at
                ));
            }
            if piece.stored_j > kind.capacity_j() {
                return Err(format!(
                    "the {} at {:?} holds more charge than it can",
                    kind.name, piece.at
                ));
            }
            claim(map, piece, kind, &mut covered)?;
        }
        Ok(())
    }

    /// Feeds every piece into a state hash.
    pub(crate) fn hash_into(&self, h: &mut Fnv64) {
        h.u64(self.pieces.len() as u64);
        for piece in &self.pieces {
            piece.hash_into(h);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::material::tests::test_materials;

    /// Test furniture, all steel: a one-tile `"crate"` in the way, a
    /// `"bench"` two tiles across that makes crafts within reach twice as
    /// fast, a `"stool"` you can walk through, a
    /// `"cabinet"` that hides what's behind it and holds a litre, a
    /// `"dock"` that holds a litre, charges cells in it at 100 W and
    /// refills oxygen canisters at 100 ml a second, and a
    /// `"pod"` two tiles across that revives you.
    pub(crate) fn test_furniture_json() -> String {
        r#"{ "furniture": [
            { "id": "crate", "name": "crate", "description": "A crate.",
              "glyph": "&", "material": "steel" },
            { "id": "bench", "name": "bench", "description": "A bench.",
              "glyph": "=", "material": "steel", "size": [2, 1],
              "crafting_speed_percent": 200 },
            { "id": "stool", "name": "stool", "description": "A stool.",
              "glyph": "h", "material": "steel", "walkable": true, "bed": true },
            { "id": "cabinet", "name": "cabinet", "description": "A cabinet.",
              "glyph": "{", "material": "steel", "blocks_sight": true, "colour": "red",
              "holds_ml": 1000 },
            { "id": "dock", "name": "dock", "description": "A dock.",
              "glyph": "0", "material": "steel", "holds_ml": 1000, "charges_w": 100,
              "refills_ml_per_s": 100 },
            { "id": "pod", "name": "pod", "description": "A pod.",
              "glyph": "0", "material": "steel", "size": [2, 1], "revives": true },
            { "id": "battery", "name": "battery", "description": "A battery.",
              "glyph": "B", "material": "steel", "stores_kj": 1, "battery_w": 50 },
            { "id": "crank", "name": "crank", "description": "A crank.",
              "glyph": "K", "material": "steel", "crank_w": 20 },
            { "id": "heater", "name": "heater", "description": "A heater.",
              "glyph": "H", "material": "steel", "draws_w": 50, "priority": 4,
              "thermostat_celsius": 25 },
            { "id": "scrubber", "name": "scrubber", "description": "A scrubber.",
              "glyph": "S", "material": "steel", "draws_w": 30, "priority": 7,
              "scrubs_pa_per_s": 4 }
        ] }"#
            .into()
    }

    /// The parsed test furniture, for other modules' tests.
    pub(crate) fn test_furniture() -> FurnitureTypes {
        let files = [ContentFile::new("test.json", test_furniture_json())];
        parse_furniture(&files, &test_materials()).expect("test furniture is valid")
    }

    fn error_of(json: &str) -> String {
        parse_furniture(&[ContentFile::new("beds.json", json)], &test_materials())
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn a_valid_file_loads_with_defaults_filled_in() {
        let all = test_furniture();
        assert_eq!(all.list().len(), 10);
        assert_eq!(all.index_of("bench"), Some(1));
        assert_eq!(all.index_of("sofa"), None);
        let crate_ = &all.list()[0];
        assert_eq!(crate_.size, [1, 1]);
        assert!(!crate_.walkable && !crate_.blocks_sight && crate_.colour.is_none());
        assert!(all.list()[2].walkable && all.list()[3].blocks_sight);
        assert_eq!((crate_.holds_ml, all.list()[3].holds_ml), (0, 1000));
        assert_eq!(crate_.crafting_speed_percent, 0, "not a workbench");
        assert_eq!(all.list()[1].crafting_speed_percent, 200);
    }

    #[test]
    fn a_game_may_have_no_furniture() {
        let none = [ContentFile::new("none.json", r#"{ "furniture": [] }"#)];
        assert!(
            parse_furniture(&none, &test_materials())
                .unwrap()
                .list()
                .is_empty()
        );
    }

    #[test]
    fn turning_a_piece_swaps_its_width_and_height() {
        let kinds = test_furniture();
        let bench = &kinds.list()[1];
        assert_eq!(bench.footprint(false), (2, 1));
        assert_eq!(bench.footprint(true), (1, 2));
        let along = Piece {
            kind: 1,
            material: 0,
            at: Pos::new(3, 4, 1),
            turned: false,
            contents: Vec::new(),
            stored_j: 0,
            condition: crate::wear::CONDITION_FULL,
        };
        let tiles: Vec<Pos> = along.tiles(bench).collect();
        assert_eq!(tiles, [Pos::new(3, 4, 1), Pos::new(4, 4, 1)]);
        let down = Piece {
            turned: true,
            ..along
        };
        let tiles: Vec<Pos> = down.tiles(bench).collect();
        assert_eq!(tiles, [Pos::new(3, 4, 1), Pos::new(3, 5, 1)]);
    }

    #[test]
    fn mistakes_are_errors_naming_the_file_or_the_furniture() {
        let typo = test_furniture_json().replace("\"glyph\"", "\"glyf\"");
        assert!(error_of(&typo).starts_with("invalid furniture file beds.json: unknown field"));
        let twice = test_furniture_json().replace("\"bench\"", "\"crate\"");
        assert_eq!(error_of(&twice), "furniture \"crate\" is defined twice");
        let wood = test_furniture_json().replacen("\"steel\"", "\"oak\"", 1);
        assert_eq!(
            error_of(&wood),
            "furniture \"crate\" is made of \"oak\", which isn't a material"
        );
        for size in ["[0, 1]", "[5, 1]"] {
            let odd = test_furniture_json().replace("[2, 1]", size);
            assert_eq!(
                error_of(&odd),
                "furniture \"bench\" needs a size from 1 to 4 tiles each way"
            );
        }
        let one = test_furniture().list()[0].clone();
        assert_eq!(
            check_list(&vec![one; 70_000]).unwrap_err().to_string(),
            "70000 kinds of furniture is too many; the most is 65535"
        );
        let charges_nothing = test_furniture_json().replace("\"holds_ml\": 1000, ", "");
        assert_eq!(
            error_of(&charges_nothing),
            "furniture \"dock\" charges cells, so it needs a holds_ml to put them in"
        );
    }

    #[test]
    fn power_machines_load_with_what_they_store_supply_and_draw() {
        let all = test_furniture();
        let battery = &all.list()[6];
        assert_eq!((battery.capacity_j(), battery.battery_w), (1000, 50));
        assert_eq!(all.list()[7].crank_w, 20);
        let heater = &all.list()[8];
        assert_eq!((heater.draws_w, heater.priority), (50, 4));
        assert_eq!(heater.thermostat_celsius, Some(25));
        assert_eq!(all.list()[9].scrubs_pa_per_s, 4);
        assert_eq!(all.list()[0].priority, 5, "the default");
    }

    #[test]
    fn scrubbers_and_thermostats_need_power_and_cranks_draw_none() {
        let mismatch = |from: &str, to: &str| {
            let odd = test_furniture_json().replace(from, to);
            assert_ne!(odd, test_furniture_json(), "{from}");
            error_of(&odd)
        };
        let message = |id: &str| {
            format!(
                "furniture \"{id}\": scrubs_pa_per_s and thermostat_celsius need draws_w, \
                 and a crank can't draw power"
            )
        };
        assert_eq!(mismatch(r#""draws_w": 50, "#, ""), message("heater"));
        assert_eq!(mismatch(r#""draws_w": 30, "#, ""), message("scrubber"));
        assert_eq!(
            mismatch(r#""crank_w": 20"#, r#""crank_w": 20, "draws_w": 1"#),
            message("crank")
        );
    }

    #[test]
    fn a_battery_needs_both_a_capacity_and_a_rate() {
        for half in [r#""stores_kj": 1"#, r#""battery_w": 50"#] {
            let odd = test_furniture_json().replace(r#""stores_kj": 1, "battery_w": 50"#, half);
            assert_eq!(
                error_of(&odd),
                "furniture \"battery\" is a battery, so it needs both stores_kj and battery_w"
            );
        }
    }

    #[test]
    fn a_workbench_must_speed_crafts_up_but_not_beyond_ten_times() {
        for speed in ["100", "1001"] {
            let odd = test_furniture_json().replace(
                "\"crafting_speed_percent\": 200",
                &format!("\"crafting_speed_percent\": {speed}"),
            );
            assert_eq!(
                error_of(&odd),
                "furniture \"bench\" needs a crafting_speed_percent from 101 to 1000, or none"
            );
        }
        for speed in ["101", "1000"] {
            let fine = test_furniture_json().replace("200", speed);
            let files = [ContentFile::new("benches.json", fine)];
            assert!(
                parse_furniture(&files, &test_materials()).is_ok(),
                "{speed}"
            );
        }
    }

    #[test]
    fn everything_about_furniture_is_part_of_the_hash() {
        let hash = |kinds: &FurnitureTypes| {
            let mut h = Fnv64::new();
            kinds.hash_into(&mut h);
            h.finish()
        };
        let base = test_furniture();
        let changes: [fn(&mut FurnitureType); 23] = [
            |f| f.bed = true,
            |f| f.stores_kj = 1,
            |f| f.battery_w = 1,
            |f| f.crank_w = 1,
            |f| f.draws_w = 1,
            |f| f.priority = 1,
            |f| f.scrubs_pa_per_s = 1,
            |f| f.thermostat_celsius = Some(0),
            |f| f.thermostat_celsius = Some(1),
            |f| f.crafting_speed_percent = 300,
            |f| f.refills_ml_per_s = 5,
            |f| f.revives = true,
            |f| f.holds_ml = 5,
            |f| f.charges_w = 5,
            |f| f.id.push('!'),
            |f| f.name.push('!'),
            |f| f.description.push('!'),
            |f| f.glyph = '%',
            |f| f.material.push('!'),
            |f| f.colour = Some(Colour::Red),
            |f| f.size = [1, 2],
            |f| f.walkable = true,
            |f| f.blocks_sight = true,
        ];
        for change in changes {
            let mut changed = base.clone();
            change(&mut changed.list[0]);
            assert_ne!(hash(&base), hash(&changed), "{:?}", changed.list[0]);
        }
    }

    /// A 6 × 4 floor with walls round it, and two pieces: a bench at
    /// (1, 1)–(2, 1) and a turned bench at (4, 1)–(4, 2).
    fn furnished() -> (Map, Furnishings) {
        let mut map = Map::filled(6, 4, 1, Tile::WALL);
        for y in 1..3 {
            for x in 1..5 {
                map.place(Pos::new(x, y, 0), 0, Tile::FLOOR);
            }
        }
        let bench = |x, turned| Piece {
            kind: 1,
            material: 0,
            at: Pos::new(x, 1, 0),
            turned,
            stored_j: 0,
            condition: crate::wear::CONDITION_FULL,
            contents: Vec::new(),
        };
        let pieces = vec![bench(1, false), bench(4, true)];
        let furnishings = Furnishings::new(pieces, &map, test_furniture().list());
        (map, furnishings)
    }

    #[test]
    fn every_tile_a_piece_covers_finds_it_and_others_find_nothing() {
        let (map, furnishings) = furnished();
        let at = |x, y| furnishings.at(&map, Pos::new(x, y, 0)).map(|p| p.at.x);
        assert_eq!((at(1, 1), at(2, 1)), (Some(1), Some(1)), "the bench");
        assert_eq!((at(4, 1), at(4, 2)), (Some(4), Some(4)), "the turned one");
        assert_eq!((at(3, 1), at(1, 2)), (None, None));
        assert_eq!(at(-1, 0), None, "off the map");
        assert_eq!(furnishings.pieces().len(), 2);
        let number = |x, y| furnishings.number_at(&map, Pos::new(x, y, 0));
        assert_eq!(
            (number(2, 1), number(4, 2), number(3, 1)),
            (Some(0), Some(1), None)
        );
    }

    #[test]
    fn loaded_furniture_must_be_known_on_the_floor_and_not_overlap() {
        let (map, furnishings) = furnished();
        let kinds = test_furniture();
        let check = |f: &Furnishings| f.check(&map, kinds.list(), 1);
        assert_eq!(check(&furnishings), Ok(()));
        let with = |change: fn(&mut Piece)| {
            let mut pieces = furnishings.pieces().to_vec();
            change(&mut pieces[0]);
            Furnishings::new(pieces, &map, kinds.list())
        };
        assert!(
            check(&with(|p| p.kind = 99))
                .unwrap_err()
                .contains("unknown kind")
        );
        assert!(
            check(&with(|p| p.material = 3))
                .unwrap_err()
                .contains("unknown material")
        );
        assert!(
            check(&with(|p| p.at.y = 0))
                .unwrap_err()
                .contains("isn't on the floor")
        );
        assert!(
            check(&with(|p| p.at.x = 5))
                .unwrap_err()
                .contains("isn't on the floor")
        );
        assert_eq!(
            check(&with(|p| p.at.x = 3)),
            Err("two pieces of furniture cover Pos { x: 4, y: 1, z: 0 }".into())
        );
    }

    #[test]
    fn where_furniture_stands_is_part_of_the_hash() {
        let hash = |f: &Furnishings| {
            let mut h = Fnv64::new();
            f.hash_into(&mut h);
            h.finish()
        };
        let (map, furnishings) = furnished();
        let kinds = test_furniture();
        let changes: [fn(&mut Piece); 5] = [
            |p| {
                p.contents
                    .push(Item::new(0, 0, crate::item::tests::test_items().list()))
            },
            |p| p.kind = 0,
            |p| p.material = 1,
            |p| p.at.y = 2,
            |p| p.turned = true,
        ];
        for change in changes {
            let mut pieces = furnishings.pieces().to_vec();
            change(&mut pieces[0]);
            let changed = Furnishings::new(pieces, &map, kinds.list());
            assert_ne!(hash(&furnishings), hash(&changed));
        }
    }
}
