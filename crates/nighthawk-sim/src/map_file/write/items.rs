//! Turning items back into a map file's item lists:
//! `{ "item": "power_cell", "charge_percent": 60 }` and so on.
//!
//! A map can only say so much about an item: its kind, its material, how
//! many, and how charged. An item with things in its pockets, or a lamp
//! switched on, can't be written, and saying so is an error.

use super::WriteError;
use crate::content::Content;
use crate::item::{Item, ItemType};

/// One line of a map's item list.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Spec {
    pub item: String,
    /// `None` when it's the item's own material.
    pub material: Option<String>,
    pub count: u32,
    pub charge_percent: Option<u8>,
}

/// The item list for `items`, in order, with runs of the same thing
/// joined into one line with a count.
pub fn list(items: &[Item], content: &Content) -> Result<Vec<Spec>, WriteError> {
    let mut specs = Vec::new();
    for item in items {
        push(&mut specs, spec(item, content)?);
    }
    Ok(specs)
}

/// Adds `spec` to the end of `list`, as one more of the last line if
/// it's the same thing.
pub fn push(list: &mut Vec<Spec>, spec: Spec) {
    match list.last_mut() {
        Some(last) if last.item == spec.item && same_but_count(last, &spec) => {
            last.count += spec.count;
        }
        _ => list.push(spec),
    }
}

fn same_but_count(a: &Spec, b: &Spec) -> bool {
    a.material == b.material && a.charge_percent == b.charge_percent
}

/// The map line for one item.
fn spec(item: &Item, content: &Content) -> Result<Spec, WriteError> {
    let kind = &content.item_types()[usize::from(item.kind)];
    let cannot = |what: &str| Err(WriteError::Undrawable(format!("{what} {}", kind.id)));
    if item.pockets.iter().any(|p| !p.is_empty()) {
        return cannot("things inside a");
    }
    if item.on {
        return cannot("a switched-on");
    }
    let material = &content.materials()[usize::from(item.material)].id;
    Ok(Spec {
        item: kind.id.clone(),
        material: (*material != kind.material).then(|| material.clone()),
        count: 1,
        charge_percent: charge_percent(item, kind, content)
            .ok_or_else(|| WriteError::Undrawable(format!("the charge of this {}", kind.id)))?,
    })
}

/// `percent` of `capacity`, worked out as the map loader does.
fn share(capacity: u64, percent: u8) -> u32 {
    u32::try_from(capacity * u64::from(percent) / 100).unwrap_or(u32::MAX)
}

/// Every percentage, 100 (the default) first.
fn percents() -> impl Iterator<Item = u8> {
    std::iter::once(100).chain(0..100)
}

/// How charged the map should say `item` is, worked back from its joules
/// or millilitres: `Some(None)` to say nothing (full, or no cell in its
/// slot), or `None` if no percentage gives exactly what it has.
fn charge_percent(item: &Item, kind: &ItemType, content: &Content) -> Option<Option<u8>> {
    let own = |capacity: u64, amount: u32| {
        let p = percents().find(|&p| share(capacity, p) == amount)?;
        Some((p != 100).then_some(p))
    };
    if let Some(canister) = &kind.canister {
        return own(u64::from(canister.capacity_ml), item.o2_ml);
    }
    if let Some(cell) = &kind.cell {
        return own(u64::from(cell.capacity_j()), item.charge_j);
    }
    match (&item.cell, kind.slot_takes()) {
        (None, _) => Some(None),
        (Some(cell), Some(takes)) => slot_percent(cell, takes, content).map(Some),
        (Some(_), None) => None,
    }
}

/// The `charge_percent` that gives a new item of kind `takes` (in its own
/// material) exactly the charge `cell` has, as a map fills a slot.
fn slot_percent(cell: &Item, takes: &str, content: &Content) -> Option<u8> {
    let kind = content.item_types().iter().find(|t| t.id == takes)?;
    let own_kind = content.item_types()[usize::from(cell.kind)].id == takes;
    let own_material = content.materials()[usize::from(cell.material)].id == kind.material;
    if !own_kind || !own_material || cell.cell.is_some() {
        return None;
    }
    let joules = kind.cell.as_ref().map_or(0, |c| u64::from(c.capacity_j()));
    let ml = kind
        .canister
        .as_ref()
        .map_or(0, |c| u64::from(c.capacity_ml));
    percents().find(|&p| share(joules, p) == cell.charge_j && share(ml, p) == cell.o2_ml)
}
