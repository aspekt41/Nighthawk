//! Facts about the world put into words: what a tile is, what lies on it,
//! what an item can do, and units like kilograms and minutes.
//!
//! Every front-end says these the same way. Nothing here knows how the
//! words are laid out or coloured: that's each front-end's own business.

use nighthawk_sim::{
    CableState, CableType, Dir, Item, ItemAt, ItemPath, ItemRef, Levels, Material, PocketType, Pos,
    Tile, Use, Wear, World, mk_to_tenths_celsius,
};

use crate::text::{self, a_or_an};

/// "ladder up" → "Ladder up".
pub fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The display name of the item type with id `id` ("scrap" → "metal
/// scrap"), or the id itself if there's no such type.
pub fn item_name(world: &World, id: &str) -> String {
    world
        .item_type_index(id)
        .and_then(|k| world.item_types().get(usize::from(k)))
        .map_or_else(|| id.to_string(), |t| t.name.clone())
}

/// "shiv", or "2 × rag": the name of the item type with id `id`, after
/// how many if more than one.
pub fn made_name(world: &World, id: &str, count: u32) -> String {
    let name = item_name(world, id);
    match count {
        1 => name,
        _ => format!("{count} × {name}"),
    }
}

/// Some items a recipe or craft uses: "2 metal scrap".
pub fn use_text(world: &World, used: &Use) -> String {
    let tag = used.tag.as_ref().map_or(String::new(), |t| format!("{t} "));
    format!("{} {tag}{}", used.count, item_name(world, &used.item))
}

/// What the recipe for the action with id `action` at `at` uses up, like
/// ": 2 metal scrap", or "" if it uses nothing or there's no recipe.
pub fn uses(world: &World, at: Pos, action: &str) -> String {
    let recipe = world.recipe_for(action, at);
    let parts: Vec<String> = recipe
        .map(|r| r.uses.iter().map(|u| use_text(world, u)).collect())
        .unwrap_or_default();
    if parts.is_empty() {
        return String::new();
    }
    format!(": {}", parts.join(", "))
}

/// Tool levels, like "CUT 1, SCREW 1".
pub fn levels_text(levels: &Levels) -> String {
    let each: Vec<String> = levels.iter().map(|(q, l)| format!("{q} {l}")).collect();
    each.join(", ")
}

/// A time in seconds as a person would say it: "45 s", "5 min", "1 min
/// 30 s".
pub fn duration(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// A temperature in mK as °C with one decimal place: 253_150 → "-20.0 °C".
pub fn celsius(mk: u32) -> String {
    let tenths = mk_to_tenths_celsius(mk);
    let sign = if tenths < 0 { "-" } else { "" };
    let tenths = tenths.unsigned_abs();
    format!("{sign}{}.{} °C", tenths / 10, tenths % 10)
}

/// Pascals as kilopascals with one decimal place, rounded: 101325 → "101.3".
pub fn kilopascals(pa: u64) -> String {
    let tenths = (pa + 50) / 100;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Tenths of a percent as a percentage: 210 → "21.0%".
pub fn percent(per_mille: u32) -> String {
    format!("{}.{}%", per_mille / 10, per_mille % 10)
}

/// Grams as kilograms with one decimal place, rounded: 785 → "0.8 kg".
pub fn kilograms(grams: u64) -> String {
    let tenths = (grams + 50) / 100;
    format!("{}.{} kg", tenths / 10, tenths % 10)
}

/// Millilitres as litres with one decimal place, rounded: 800 → "0.8".
pub fn litres(ml: u64) -> String {
    let tenths = (ml + 50) / 100;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Milliwatts as watts, without needless zeros: 45000 → "45", 40 → "0.04".
pub fn watts(milliwatts: u32) -> String {
    let (whole, thousandths) = (milliwatts / 1000, milliwatts % 1000);
    if thousandths == 0 {
        return whole.to_string();
    }
    let fraction = format!("{thousandths:03}");
    format!("{whole}.{}", fraction.trim_end_matches('0'))
}

/// A melting point for the look panel: "1450 °C", or "never" for things
/// that burn instead.
pub fn melts(celsius: Option<i32>) -> String {
    celsius.map_or_else(|| "never".into(), |c| format!("{c} °C"))
}

/// The tool levels that do action `action` to a material, like "LASER 2",
/// or "nothing".
pub fn worked_by(m: &Material, action: &str) -> String {
    let Some(levels) = m.worked_by.get(action) else {
        return "nothing".into();
    };
    let each: Vec<String> = levels
        .iter()
        .map(|(quality, level)| format!("{quality} {level}"))
        .collect();
    // Any one of them will do: "LASER 1/SAW 2".
    each.join("/")
}

/// What to call the tile at `at`: the furniture standing there, or its
/// structure's name ("Open door" is a structure of its own).
pub fn tile_name(world: &World, at: Pos, tile: Tile) -> String {
    if let Some(kind) = world.furniture_kind_at(at) {
        return capitalised(&kind.name);
    }
    world
        .structure_at(at)
        .map_or_else(|| solid_or_open(tile).into(), |s| capitalised(&s.name))
}

/// What to call a tile with no structure to name it (which a map never
/// has, but the panel shouldn't fail): what it's like.
pub fn solid_or_open(tile: Tile) -> &'static str {
    if tile.walkable {
        "Open space"
    } else {
        "Something solid"
    }
}

/// What the thing at `at` is made of: the furniture standing there, or
/// else the tile itself.
pub fn material_here(world: &World, at: Pos) -> Option<&Material> {
    let piece = world.furniture_at(at);
    piece
        .and_then(|p| world.materials().get(usize::from(p.material)))
        .or_else(|| world.material_at(at))
}

/// "N", "E", "S" or "W": which side of a door a gauge reads.
pub fn side_letter(dir: Dir) -> &'static str {
    match dir {
        Dir::North => "N",
        Dir::East => "E",
        Dir::South => "S",
        _ => "W",
    }
}

/// The About text for a tile in sight: what lies there, then what stands
/// there (furniture, or else the structure) and what that's made of.
pub fn seen_description(world: &World, at: Pos) -> String {
    let furniture = world.furniture_kind_at(at).map(|k| k.description.as_str());
    // A lamp or readout on a dead circuit says so (D66).
    let structure = world.structure_description(at);
    let standing = furniture.or(structure).unwrap_or("");
    let material = material_here(world, at)
        .map_or(String::new(), |m| format!("{}: {}", m.name, m.description));
    let items = items_here(world, at);
    let inside = inside_here(world, at);
    // What matters most comes first: the About panel has only a few
    // lines, so the network's budget goes before the cable's description.
    let budget = budget_here(world, at);
    let wiring = cable_here(world, at).map_or(String::new(), |(kind, state)| {
        format!(
            "Wiring: {} ({state}). {budget}{} ",
            kind.name, kind.description
        )
    });
    let charge = charge_here(world, at);
    let machine = machine_here(world, at);
    let condition = condition_here(world, at);
    format!("{items}{condition}{machine}{standing} {inside}{charge}{wiring}{material}")
}

/// For each thing at `at` that wears (D89), how worn it is: "Emergency
/// light: 64%. ", or once it's broken, what repairing it takes: "Power
/// cable: broken; repairing it takes 1 insulated cable. " First, since it's
/// what you'd come to look for. Nothing for anything new, or that doesn't
/// wear.
pub fn condition_here(world: &World, at: Pos) -> String {
    // As good as new isn't worth saying.
    let worn = world.wearing_at(at).into_iter();
    let worn = worn.filter(|&(_, c)| c < nighthawk_sim::CONDITION_FULL);
    let said = worn.filter_map(|(part, condition)| {
        let (kind, _) = world.part_kind(part)?;
        let name = capitalised(&text::part_name(world, kind));
        Some(match condition {
            0 => {
                let parts = world.repair_parts(part).into_iter();
                let named: Vec<String> = parts
                    .map(|(item, count)| {
                        let name = &world.item_types()[usize::from(item)].name;
                        format!("{count} {name}")
                    })
                    .collect();
                match named.is_empty() {
                    true => format!("{name}: broken. "),
                    false => {
                        format!("{name}: broken; repairing it takes {}. ", named.join(", "))
                    }
                }
            }
            c => format!("{name}: {}%. ", nighthawk_sim::percent(c)),
        })
    });
    said.collect()
}

/// For a furniture machine at `at`, like a heater: whether it has power,
/// first, since the About panel is short (D79). Nothing for anything else.
pub fn machine_here(world: &World, at: Pos) -> String {
    match world.furniture_powered(&world.power_grid(), at) {
        Some(true) => "It has power. ".into(),
        Some(false) => "It has no power. ".into(),
        None => String::new(),
    }
}

/// For a battery bank at `at`: "It holds 18 of 240 kJ. " Nothing for
/// anything else (D78).
pub fn charge_here(world: &World, at: Pos) -> String {
    let capacity = world.furniture_kind_at(at).map_or(0, |k| k.capacity_j());
    match (capacity, world.furniture_at(at)) {
        (1.., Some(piece)) => format!(
            "It holds {} of {} kJ. ",
            piece.stored_j / 1000,
            capacity / 1000
        ),
        _ => String::new(),
    }
}

/// For a tile whose cable is on a network: what the network supplies,
/// draws and stores. "Its network: 20 of 400 W used, 400 W supplied,
/// batteries 18 of 240 kJ. " (D78).
pub fn budget_here(world: &World, at: Pos) -> String {
    let grid = world.power_grid();
    let Some(budget) = world.network_budget(&grid, at) else {
        return String::new();
    };
    let batteries = match budget.capacity_j {
        0 => String::new(),
        capacity => format!(
            ", batteries {} of {} kJ",
            budget.stored_j / 1000,
            capacity / 1000
        ),
    };
    format!(
        "Its network: {} of {} W wanted has power, {} W supplied{batteries}. ",
        budget.used_w, budget.demand_w, budget.supply_w
    )
}

/// The kind of cable run through the tile at `at`, if any, and what it's
/// doing in a word: "live", "dead" (no power reaches it) or "cut" (it
/// carries nothing) (D76).
pub fn cable_here(world: &World, at: Pos) -> Option<(&CableType, &'static str)> {
    let kind = world.map().cable_at(at)?;
    let cable = world.content().cables().get(usize::from(kind))?;
    let state = match world.cable_state(&world.power_grid(), at)? {
        CableState::Live => "live",
        CableState::OnBatteries => "on batteries",
        CableState::Dead => "dead",
        CableState::Broken => "cut",
    };
    Some((cable, state))
}

/// For a container standing at `at`: "Inside: basic laser cutter
/// (Aluminium Alloy), hand lamp (Aluminium Alloy). ", or "It's empty. ".
/// Nothing for anything else.
pub fn inside_here(world: &World, at: Pos) -> String {
    let container = world.furniture_kind_at(at).is_some_and(|k| k.holds_ml > 0);
    let contents = world.furniture_at(at).map_or(&[][..], |p| &p.contents[..]);
    match (container, contents) {
        (false, _) => String::new(),
        (true, []) => "It's empty. ".into(),
        (true, items) => format!(
            "Inside: {}. ",
            counted_names(world, items.iter()).join(", ")
        ),
    }
}

/// "On the floor: basic laser cutter (Aluminium Alloy), 4 × scrap
/// (Steel). ", or nothing if the floor is bare. Identical items are
/// counted together, in the order they first appear.
pub fn items_here(world: &World, at: Pos) -> String {
    let names = counted_names(world, world.items_at(at));
    if names.is_empty() {
        return String::new();
    }
    format!("On the floor: {}. ", names.join(", "))
}

/// The names of `items`, with identical ones counted together in the
/// order they first appear: "basic laser cutter (Aluminium Alloy)",
/// "4 × scrap (Steel)".
///
/// `'a` is a lifetime: it says the items are borrowed from somewhere that
/// lives at least as long as the iterator does.
pub fn counted_names<'a>(world: &World, items: impl Iterator<Item = &'a Item>) -> Vec<String> {
    let mut counted: Vec<(ItemRef, usize)> = Vec::new();
    for item in items {
        match counted.iter_mut().find(|(id, _)| *id == item.id()) {
            Some((_, n)) => *n += 1,
            None => counted.push((item.id(), 1)),
        }
    }
    counted
        .iter()
        .map(|&(id, n)| match n {
            1 => text::item_name(world, id),
            _ => format!("{n} × {}", text::item_name(world, id)),
        })
        .collect()
}

/// The About text for a tile out of sight: the description of the
/// furniture or structure remembered there, or nothing.
pub fn remembered_description(world: &World, at: Pos) -> String {
    let Some(seen) = world.remembered(at) else {
        return String::new();
    };
    let furniture = seen
        .furniture
        .and_then(|k| world.content().furniture().get(usize::from(k)))
        .map(|f| f.description.as_str());
    let structure = world.structures().get(usize::from(seen.structure));
    // What a readout or lamp on a circuit says depends on the circuit
    // now, which you can't see from here (D66).
    if furniture.is_none()
        && let Some(s) = structure.filter(|s| s.unpowered_description.is_some())
    {
        return format!("The {}. You can't read it from here.", s.name);
    }
    let structure = structure.map(|s| s.description.as_str());
    furniture.or(structure).unwrap_or("").to_string()
}

/// Everything worth knowing about `item`, a sentence each: weight and
/// size, tool qualities, light, power and what wearing it gives.
pub fn item_facts(world: &World, item: &Item) -> Vec<String> {
    let ctx = world.item_context();
    let kind = &world.item_types()[usize::from(item.kind)];
    let (mass, volume) = (kilograms(ctx.mass_g(item)), litres(ctx.volume_ml(item)));
    let mut facts = vec![format!("It weighs {mass} and takes up {volume} L.")];
    if !kind.qualities.is_empty() {
        facts.push(format!("It has {}.", levels_text(&kind.qualities)));
    }
    if kind.light > 0 {
        facts.push(format!("It lights {} tiles around it.", kind.light));
    }
    let charge = power_text(world, item);
    if let Some(power) = &kind.power {
        let cell = charge.clone().unwrap_or_default();
        facts.push(format!(
            "It runs on a power cell, drawing {} W: {cell}.",
            power.watts
        ));
    }
    if kind.cell.is_some() {
        facts.push(format!(
            "A power cell, holding {}.",
            charge.unwrap_or_default()
        ));
    }
    facts.extend(air_fact(world, item));
    if let Some(canister) = &kind.canister {
        facts.push(format!(
            "An oxygen canister, holding {} of {} L.",
            litres(u64::from(item.o2_ml)),
            litres(u64::from(canister.capacity_ml))
        ));
    }
    if kind.canister.is_some() || kind.air().is_some() {
        facts.extend(refill_fact(world, kind.canister.is_some()));
    }
    facts.extend(kind.wear.as_ref().map(wear_fact));
    facts
}

/// Where a canister refills (D69): "Its canister refills beside a stasis
/// chamber." Only the kinds of furniture on this ship count. `None` if
/// nothing on this ship refills one.
pub fn refill_fact(world: &World, loose: bool) -> Option<String> {
    let on_ship = |kind: usize| {
        world
            .furniture()
            .iter()
            .any(|p| usize::from(p.kind) == kind)
    };
    let refillers: Vec<&str> = (world.content().furniture().iter().enumerate())
        .filter(|&(kind, k)| k.refills_ml_per_s > 0 && on_ship(kind))
        .map(|(_, k)| k.name.as_str())
        .collect();
    let (first, rest) = refillers.split_first()?;
    let names = rest
        .iter()
        .fold(a_or_an(first), |all, n| format!("{all} or {}", a_or_an(n)));
    Some(if loose {
        format!("Put it inside {names} to refill it.")
    } else {
        format!("Its canister refills beside {names} while you wear it, or inside with the suit.")
    })
}

/// What a sealed suit breathes from (D67): "Sealed, it breathes 36 ml of
/// oxygen a second from its canister: 6.2 of 8.0 L, 2:52 left." `None`
/// for anything else.
pub fn air_fact(world: &World, item: &Item) -> Option<String> {
    let kind = &world.item_types()[usize::from(item.kind)];
    let air = kind.air()?;
    let start = format!(
        "Sealed, it breathes {} ml of oxygen a second from its canister",
        air.ml_per_s
    );
    let Some(canister) = item.cell.as_deref() else {
        return Some(format!("{start}, but there's none in it."));
    };
    let full = world.item_types()[usize::from(canister.kind)]
        .canister
        .as_ref()
        .map_or(0, |c| c.capacity_ml);
    let left = canister.o2_ml / air.ml_per_s.max(1);
    Some(format!(
        "{start}: {} of {} L, {} left.",
        litres(u64::from(canister.o2_ml)),
        litres(u64::from(full)),
        text::minutes_seconds(left)
    ))
}

/// What wearing something gives: "Worn on the feet, with a boot sheath
/// of 0.2 L."
pub fn wear_fact(wear: &Wear) -> String {
    match wear.pockets.as_slice() {
        [] => format!("Worn on the {}.", wear.slot),
        [one] => format!(
            "Worn on the {}, with a {} of {} L.",
            wear.slot,
            one.name,
            litres(u64::from(one.volume_ml))
        ),
        many => format!("Worn on the {}, with {} pockets.", wear.slot, many.len()),
    }
}

/// What the inventory says about an item's power: a cell's charge ("180/300
/// kJ"); for something that runs on a cell, whether it's on and its cell's
/// charge ("on, cell 120/300 kJ"), or "no cell"; nothing for anything else.
pub fn power_text(world: &World, item: &Item) -> Option<String> {
    let kind = world.item_types().get(usize::from(item.kind))?;
    let charge = world
        .charge(item)
        .map(|(have, full)| format!("{}/{} kJ", have / 1000, full / 1000));
    if kind.cell.is_some() {
        return charge;
    }
    kind.power.as_ref()?;
    let on = if item.on { "on, " } else { "" };
    Some(charge.map_or_else(|| "no cell".into(), |c| format!("{on}cell {c}")))
}

/// Where something you could put on is: "carried", "on the floor", or
/// "in the locker".
pub fn place(world: &World, at: ItemAt) -> String {
    match at {
        ItemAt::Carried(_) => "carried".into(),
        ItemAt::Floor(_) => "on the floor".into(),
        ItemAt::Inside { piece, .. } => {
            let kind = world.furniture().get(piece).map(|p| p.kind);
            let furniture = kind.and_then(|k| world.content().furniture().get(usize::from(k)));
            format!(
                "in the {}",
                furniture.map_or("container", |f| f.name.as_str())
            )
        }
    }
}

/// Where `item` is worn, like "feet": its slot.
pub fn slot_of(world: &World, item: &Item) -> String {
    let kind = world.item_types().get(usize::from(item.kind));
    kind.and_then(|k| k.wear.as_ref())
        .map_or_else(String::new, |w| w.slot.clone())
}

/// How full a pocket is, by volume and weight: "0.3/2.0 L  0.4/5.0 kg".
pub fn pocket_fill(world: &World, pocket: &PocketType, held: &[Item]) -> String {
    let ctx = world.item_context();
    let volume: u64 = held.iter().map(|i| ctx.volume_ml(i)).sum();
    let mass: u64 = held.iter().map(|i| ctx.mass_g(i)).sum();
    format!(
        "{}/{} L  {}/{}",
        litres(volume),
        litres(u64::from(pocket.volume_ml)),
        kilograms(mass).trim_end_matches(" kg"),
        kilograms(u64::from(pocket.max_mass_g)),
    )
}

/// Every pocket you could move the item at `from` to: all your pockets but
/// the one it's in, as (worn item, pocket) numbers.
pub fn pockets_to_move_to(world: &World, from: ItemPath) -> Vec<(usize, usize)> {
    let types = world.item_types();
    let all = world.worn().iter().enumerate().flat_map(|(w, wearing)| {
        let pockets = types[usize::from(wearing.kind)].pockets().len();
        (0..pockets).map(move |p| (w, p))
    });
    all.filter(|&place| place != (from.worn, from.pocket))
        .collect()
}

/// The eight ways, with their names.
const WAYS: [(Dir, &str); 8] = [
    (Dir::North, "north"),
    (Dir::NorthEast, "north-east"),
    (Dir::East, "east"),
    (Dir::SouthEast, "south-east"),
    (Dir::South, "south"),
    (Dir::SouthWest, "south-west"),
    (Dir::West, "west"),
    (Dir::NorthWest, "north-west"),
];

/// Which way `p` is from you, in a word: "here", "north", "south-west",
/// or "nearby" for anywhere further.
pub fn way_to(world: &World, p: Pos) -> &'static str {
    let me = world.player();
    if p == me {
        return "here";
    }
    let way = WAYS.iter().find(|(dir, _)| me.step(*dir) == p);
    way.map_or("nearby", |&(_, name)| name)
}

/// Groups `items` into stacks of items exactly like each other (the same
/// kind, material and charge), in the order each first appears.
pub fn stacks<T: Copy>(items: &[(T, &Item)]) -> Vec<Vec<T>> {
    let mut groups: Vec<(&Item, Vec<T>)> = Vec::new();
    for &(at, item) in items {
        match groups.iter_mut().find(|(first, _)| *first == item) {
            Some((_, stack)) => stack.push(at),
            None => groups.push((item, vec![at])),
        }
    }
    groups.into_iter().map(|(_, stack)| stack).collect()
}
