//! Reserve each physical ingredient once, even when material tags overlap.

use crate::{Blocked, Content, ItemRef, Use};
use std::collections::VecDeque;

/// A carried item (no piece) or one in the specified piece of furniture.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stock {
    pub piece: Option<usize>,
    pub item: ItemRef,
}

/// Assign one more item to this ingredient row. If a suitable item is
/// reserved, an earlier row can move to an alternative. Each row is visited
/// at most once per search, even if two tags match exactly the same stock.
fn reserve(row: usize, choices: &[Vec<usize>], owners: &mut [Option<usize>]) -> bool {
    let mut queue = VecDeque::from([row]);
    let mut via = vec![None; choices.len()];
    via[row] = Some((row, 0));
    while let Some(current) = queue.pop_front() {
        for &slot in &choices[current] {
            match owners[slot] {
                None => {
                    assign_path(row, current, slot, &via, owners);
                    return true;
                }
                Some(owner) if via[owner].is_none() => {
                    via[owner] = Some((current, slot));
                    queue.push_back(owner);
                }
                _ => {}
            }
        }
    }
    false
}

/// Starting at the free item, move each displaced row onto its alternative.
fn assign_path(
    row: usize,
    mut claim: usize,
    mut slot: usize,
    via: &[Option<(usize, usize)>],
    owners: &mut [Option<usize>],
) {
    while claim != row {
        owners[slot] = Some(claim);
        (claim, slot) = via[claim].expect("visited through a reserved item");
    }
    owners[slot] = Some(row);
}

/// Whether `item` will do for `used`, whose item type is number `kind`:
/// the right kind, of a material with its tag if it names one.
fn fits(content: &Content, used: &Use, kind: u16, item: ItemRef) -> bool {
    item.kind == kind
        && used
            .tag
            .as_ref()
            .is_none_or(|tag| content.materials()[usize::from(item.material)].has_tag(tag))
}

/// The different items in `stock` that could fill `used` on their own
/// (D84): each kind and material there's enough of, with how many there
/// are, in the order first found.
pub(crate) fn varieties(content: &Content, used: &Use, stock: &[Stock]) -> Vec<(ItemRef, u32)> {
    let Some(kind) = content.item_type_index(&used.item) else {
        return Vec::new();
    };
    let mut found: Vec<(ItemRef, u32)> = Vec::new();
    for entry in stock.iter().filter(|e| fits(content, used, kind, e.item)) {
        match found.iter_mut().find(|(item, _)| *item == entry.item) {
            Some((_, count)) => *count += 1,
            None => found.push((entry.item, 1)),
        }
    }
    found.retain(|&(_, count)| count >= used.count);
    found
}

/// Plan consumption in recipe order and then in pocket and locker order,
/// so a craft still inherits the material of its first consumed item.
pub(crate) fn plan(
    content: &Content,
    uses: &[Use],
    picks: &[Option<ItemRef>],
    stock: &[Stock],
) -> Result<Vec<(Stock, usize)>, Blocked> {
    let mut choices = Vec::new();
    let mut owners = vec![None; stock.len()];
    for (row, used) in uses.iter().enumerate() {
        let kind = content
            .item_type_index(&used.item)
            .ok_or(Blocked::NotPossible)?;
        // With a pick for this row (D84), only items just like it do.
        let pick = picks.get(row).copied().flatten();
        let matches = |entry: &Stock| {
            fits(content, used, kind, entry.item) && pick.is_none_or(|p| p == entry.item)
        };
        // Pockets first, then nearby lockers. Within either source take
        // the last matching items put there, as for ordinary crafting.
        let mut slots = Vec::new();
        let mut offset = 0;
        for pile in stock.chunk_by(|a, b| a.piece == b.piece) {
            slots.extend(
                pile.iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, entry)| matches(entry))
                    .map(|(i, _)| offset + i),
            );
            offset += pile.len();
        }
        choices.push(slots);
        for have in 0..used.count {
            if !reserve(row, &choices, &mut owners) {
                let tags = content.material_tags();
                let tag = used
                    .tag
                    .as_ref()
                    .and_then(|t| tags.iter().position(|&known| known == t))
                    .and_then(|i| u16::try_from(i).ok());
                return Err(Blocked::Missing {
                    item: kind,
                    tag,
                    need: used.count,
                    have,
                });
            }
        }
    }
    let mut selected: Vec<_> = owners
        .into_iter()
        .zip(stock)
        .filter_map(|(row, &item)| Some((row?, item)))
        .collect();
    selected.sort_by_key(|&(row, _)| row);
    Ok(selected
        .chunk_by(|a, b| a == b)
        .map(|group| (group[0].1, group.len()))
        .collect())
}
