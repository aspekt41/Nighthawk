//! The M2 exit test (decision D73): every craft can be made on the ship,
//! from a fresh start. Since M3.1 (D75), every construction can be built
//! too.
//!
//! It doesn't play the game. It works out everything a player could get
//! hold of: it starts from what's on the ship (what you wear, what lies
//! about, what's in lockers), then keeps following every recipe
//! (smashing, dismantling, cutting, repairing), making every craft and
//! building every construction whose tools and ingredients can already be
//! had, until nothing new turns up. Every craft must be among those that
//! can be made by then, and every construction among those that can be
//! built.
//!
//! Only kinds are checked, not counts: there's plenty of scrap, and a
//! test of amounts would be a test of the map, not of the links between
//! the content files. Content that breaks a link (a craft that uses
//! something nothing gives, or needs a tool nothing has) fails here, with
//! what it lacks.

mod common;

use std::collections::BTreeSet;

use nighthawk_sim::{
    Builds, Construction, Craft, CraftMaterial, Item, Levels, Recipe, RecipeMaterial, Use, World,
};

/// An item type, structure or furniture id, with a material id.
type Thing = (String, String);

/// Everything that can be had so far.
#[derive(Default)]
struct Had {
    /// Each kind of item, with each material it can be had in.
    items: BTreeSet<Thing>,
    /// Each structure on the map or that a recipe makes, with its material.
    structures: BTreeSet<Thing>,
    /// Each kind of furniture on the map or that can be built, with its
    /// material.
    furniture: BTreeSet<Thing>,
    /// Each kind of cable in the ship's wiring or that can be laid or made
    /// by a recipe, with its material (D76).
    cables: BTreeSet<Thing>,
}

impl Had {
    /// How much is known, to tell when a round found nothing new.
    fn size(&self) -> usize {
        self.items.len() + self.structures.len() + self.furniture.len() + self.cables.len()
    }

    fn has_item(&self, id: &str) -> bool {
        self.items.iter().any(|(item, _)| item == id)
    }
}

/// The item's type id and material id.
fn thing_of(world: &World, item: &Item) -> Thing {
    let kind = &world.item_types()[usize::from(item.kind)].id;
    let material = &world.content().materials()[usize::from(item.material)].id;
    (kind.clone(), material.clone())
}

/// What's on the ship from the start: every item placed anywhere
/// (including what's in pockets and cells), every structure, and every
/// piece of furniture.
fn on_the_ship(world: &World) -> Had {
    let mut had = Had::default();
    let mut items: Vec<&Item> = world.worn().iter().collect();
    items.extend(world.floor_items().iter().map(|f| &f.item));
    items.extend(world.furniture().iter().flat_map(|p| p.contents.iter()));
    while let Some(item) = items.pop() {
        had.items.insert(thing_of(world, item));
        items.extend(item.pockets.iter().flatten());
        items.extend(item.cell.as_deref());
    }
    for p in world.map().positions() {
        if let (Some(s), Some(m)) = (world.structure_at(p), world.material_at(p)) {
            had.structures.insert((s.id.clone(), m.id.clone()));
        }
        let kind = world.map().cable_at(p);
        if let Some(cable) = kind.and_then(|k| world.content().cables().get(usize::from(k))) {
            had.cables
                .insert((cable.id.clone(), cable.material.clone()));
        }
    }
    let (kinds, materials) = (world.content().furniture(), world.content().materials());
    for piece in world.furniture() {
        let kind = kinds[usize::from(piece.kind)].id.clone();
        let material = materials[usize::from(piece.material)].id.clone();
        had.furniture.insert((kind, material));
    }
    had
}

/// The best level of each quality among the tools that can be had. A
/// powered tool counts only if the cell it takes can be had too (your
/// stasis chamber charges it).
fn levels(world: &World, had: &Had) -> Levels {
    let mut best = Levels::new();
    let kinds = world.item_types().iter();
    let usable = kinds.filter(|k| had.has_item(&k.id)).filter(|k| {
        k.power.is_none()
            || world
                .item_types()
                .iter()
                .any(|candidate| k.accepts(candidate) && had.has_item(&candidate.id))
    });
    for (quality, &level) in usable.flat_map(|k| &k.qualities) {
        let entry = best.entry(quality.clone()).or_insert(0);
        *entry = (*entry).max(level);
    }
    best
}

/// Whether every tool level in `needs` is met by `levels`.
fn meets(levels: &Levels, needs: &Levels) -> bool {
    needs
        .iter()
        .all(|(quality, &level)| levels.get(quality).is_some_and(|&have| have >= level))
}

/// Whether `material` has the tag `tag` (always, if there's no tag).
fn tagged(world: &World, material: &str, tag: Option<&String>) -> bool {
    let Some(tag) = tag else {
        return true;
    };
    let materials = world.content().materials().iter();
    materials
        .filter(|m| m.id == material)
        .any(|m| m.tags.contains(tag))
}

/// The materials `used` can be had in: those of its item with its tag.
fn materials_for(world: &World, had: &Had, used: &Use) -> Vec<String> {
    let fits = |(item, material): &&Thing| {
        *item == used.item && tagged(world, material, used.tag.as_ref())
    };
    had.items
        .iter()
        .filter(fits)
        .map(|(_, m)| m.clone())
        .collect()
}

/// The material an item type is made of, unless something says otherwise.
fn own_material(world: &World, item: &str) -> String {
    let kind = world.item_types().iter().find(|k| k.id == item);
    kind.map(|k| k.material.clone()).unwrap_or_default()
}

/// The materials of the things `recipe` works on that can be had: its
/// furniture, its cable, or else the structure it starts from.
fn targets(had: &Had, recipe: &Recipe) -> Vec<String> {
    let (pool, id) = match (&recipe.furniture, &recipe.cable, &recipe.from) {
        (Some(id), _, _) => (&had.furniture, id),
        (None, Some(id), _) => (&had.cables, id),
        (None, None, Some(id)) => (&had.structures, id),
        (None, None, None) => return Vec::new(),
    };
    let same = pool.iter().filter(|(thing, _)| thing == id);
    same.map(|(_, material)| material.clone()).collect()
}

/// Whether one of the levels `material` lists for `action` is met: what
/// an action that asks the material (cutting) needs.
fn material_allows(world: &World, levels: &Levels, action: &str, material: &str) -> bool {
    let found = world
        .content()
        .materials()
        .iter()
        .find(|m| m.id == material);
    let options = found.and_then(|m| m.worked_by.get(action));
    let met = |(quality, &level): (&String, &u8)| levels.get(quality).is_some_and(|&h| h >= level);
    options.is_some_and(|options| options.iter().any(met))
}

/// Whether `recipe` can be followed on something made of `material`.
fn recipe_works(
    world: &World,
    had: &Had,
    levels: &Levels,
    recipe: &Recipe,
    material: &str,
) -> bool {
    let actions = world.content().actions();
    let action = actions.iter().find(|a| a.id == recipe.action);
    let asks_material = action.is_some_and(|a| a.tool_from_material);
    let tool = !asks_material || material_allows(world, levels, &recipe.action, material);
    let uses = recipe
        .uses
        .iter()
        .all(|u| !materials_for(world, had, u).is_empty());
    tool && uses && meets(levels, &recipe.needs)
}

/// Adds what following `recipe` on something made of `material` gives:
/// its items, and the structure it leaves.
fn follow(world: &World, had: &mut Had, recipe: &Recipe, material: String) {
    for give in &recipe.gives {
        let made_of = give.material.clone();
        let made_of = made_of.unwrap_or_else(|| own_material(world, &give.item));
        had.items.insert((give.item.clone(), made_of));
    }
    if let Some(to) = &recipe.cable_to {
        had.cables.insert((to.clone(), cable_material(world, to)));
    }
    let Some(to) = &recipe.to else {
        return;
    };
    let materials = match (recipe.material, recipe.uses.first()) {
        (RecipeMaterial::FromUsed, Some(first)) => materials_for(world, had, first),
        _ => vec![material],
    };
    for made_of in materials {
        had.structures.insert((to.clone(), made_of));
    }
}

/// Whether `craft` can be made: its tools and every kind it uses.
fn craft_works(world: &World, had: &Had, levels: &Levels, craft: &Craft) -> bool {
    let uses = craft
        .uses
        .iter()
        .all(|u| !materials_for(world, had, u).is_empty());
    uses && meets(levels, &craft.needs)
}

/// Adds what `craft` makes, in each material it can come in.
fn make(world: &World, had: &mut Had, craft: &Craft) {
    let materials = match (craft.material, craft.uses.first()) {
        (CraftMaterial::FromUsed, Some(first)) => materials_for(world, had, first),
        _ => vec![own_material(world, &craft.makes)],
    };
    for made_of in materials {
        had.items.insert((craft.makes.clone(), made_of));
    }
}

/// Whether `construction` can be built: something it's built on can be
/// had, and so can its tools and every kind it uses.
fn build_works(world: &World, had: &Had, levels: &Levels, construction: &Construction) -> bool {
    let somewhere = construction
        .on
        .iter()
        .any(|on| had.structures.iter().any(|(s, _)| s == on));
    let uses = construction
        .uses
        .iter()
        .all(|u| !materials_for(world, had, u).is_empty());
    somewhere && uses && meets(levels, &construction.needs)
}

/// Adds what `construction` builds, in each material it can come in.
fn build(world: &World, had: &mut Had, construction: &Construction) {
    let (pool, id, own) = match construction.builds() {
        Builds::Structure(id) => {
            let s = world.structures().iter().find(|s| s.id == id);
            (&mut had.structures, id, s.map(|s| s.material.clone()))
        }
        Builds::Furniture(id) => {
            let f = world.content().furniture().iter().find(|f| f.id == id);
            (&mut had.furniture, id, f.map(|f| f.material.clone()))
        }
        Builds::Cable(id) => (&mut had.cables, id, Some(cable_material(world, id))),
    };
    let materials = match (construction.material, construction.uses.first()) {
        (CraftMaterial::FromUsed, Some(first)) => {
            let fits = |(item, material): &&Thing| {
                *item == first.item && tagged(world, material, first.tag.as_ref())
            };
            let items = had.items.iter().filter(fits);
            items.map(|(_, m)| m.clone()).collect()
        }
        _ => own.into_iter().collect::<Vec<_>>(),
    };
    for made_of in materials {
        pool.insert((id.to_string(), made_of));
    }
}

/// The material of the kind of cable `id`.
fn cable_material(world: &World, id: &str) -> String {
    let kind = world.content().cables().iter().find(|c| c.id == id);
    kind.map(|c| c.material.clone()).unwrap_or_default()
}

/// Follows every recipe, makes every craft and builds every construction
/// that can be, round after round, until a round finds nothing new.
fn everything_that_can_be_had(world: &World) -> Had {
    let mut had = on_the_ship(world);
    loop {
        let before = had.size();
        one_round(world, &mut had);
        if had.size() == before {
            return had;
        }
    }
}

/// One round: every recipe that can be followed on anything it works on,
/// then every craft that can be made, then every construction that can
/// be built, with the tools had at its start.
fn one_round(world: &World, had: &mut Had) {
    let levels = levels(world, had);
    for recipe in world.content().recipes() {
        follow_wherever_it_works(world, had, &levels, recipe);
    }
    for craft in world.content().crafts() {
        if craft_works(world, had, &levels, craft) {
            make(world, had, craft);
        }
    }
    for construction in world.content().constructions() {
        if build_works(world, had, &levels, construction) {
            build(world, had, construction);
        }
    }
}

/// Follows `recipe` on each material its target can be had in, where it
/// works.
fn follow_wherever_it_works(world: &World, had: &mut Had, levels: &Levels, recipe: &Recipe) {
    for material in targets(had, recipe) {
        if recipe_works(world, had, levels, recipe, &material) {
            follow(world, had, recipe, material);
        }
    }
}

/// What stops `craft`: the tools it needs that can't be had, and the
/// kinds it uses that can't.
fn why_not(world: &World, had: &Had, levels: &Levels, craft: &Craft) -> String {
    let tools = craft.needs.iter().filter(|&(quality, &level)| {
        let have = levels.get(quality).copied().unwrap_or(0);
        have < level
    });
    let tools: Vec<String> = tools.map(|(q, l)| format!("{q} {l}")).collect();
    let uses = craft
        .uses
        .iter()
        .filter(|u| materials_for(world, had, u).is_empty());
    let uses: Vec<&str> = uses.map(|u| u.item.as_str()).collect();
    format!("{}: no {tools:?}, nothing gives {uses:?}", craft.id)
}

/// A new game on the big ship, the Nighthawk (M4.4).
fn nighthawk() -> World {
    let path = common::data_dir().join("maps/nighthawk.json");
    let text = std::fs::read_to_string(path).expect("the Nighthawk is readable");
    World::new(common::parse(&text), 1)
}

#[test]
fn every_craft_can_be_made_on_either_ship_from_a_fresh_start() {
    for world in [common::start_world(1), nighthawk()] {
        crafts_can_be_made(&world);
    }
}

#[test]
fn on_the_nighthawk_every_kind_of_item_and_every_tool_quality_can_be_had() {
    // The starting ship lacks some things found only on the big one, like
    // the crowbar; the big ship has everything.
    let world = nighthawk();
    let had = everything_that_can_be_had(&world);
    let levels = levels(&world, &had);
    for kind in world.item_types() {
        assert!(had.has_item(&kind.id), "nothing gives a {}", kind.id);
    }
    for quality in world.content().qualities() {
        assert!(
            levels.contains_key(&quality.id),
            "nothing has {}",
            quality.id
        );
    }
    assert_eq!(levels.get("LASER"), Some(&2), "the industrial cutter");
    assert_eq!(levels.get("PRY"), Some(&2), "the crowbar");
}

fn crafts_can_be_made(world: &World) {
    let had = everything_that_can_be_had(world);
    let levels = levels(world, &had);
    let crafts = world.content().crafts().iter();
    let stuck: Vec<String> = crafts
        .filter(|c| !craft_works(world, &had, &levels, c))
        .map(|c| why_not(world, &had, &levels, c))
        .collect();
    assert!(stuck.is_empty(), "can't be made:\n{}", stuck.join("\n"));
    // And so every tool quality can be had.
    for quality in world.content().qualities() {
        assert!(
            levels.contains_key(&quality.id),
            "nothing has {}",
            quality.id
        );
    }
}

#[test]
fn every_construction_can_be_built_on_either_ship_from_a_fresh_start() {
    for world in [common::start_world(1), nighthawk()] {
        constructions_can_be_built(&world);
    }
}

fn constructions_can_be_built(world: &World) {
    let had = everything_that_can_be_had(world);
    let levels = levels(world, &had);
    let constructions = world.content().constructions().iter();
    let stuck: Vec<&str> = constructions
        .filter(|c| !build_works(world, &had, &levels, c))
        .map(|c| c.id.as_str())
        .collect();
    assert!(stuck.is_empty(), "can't be built: {stuck:?}");
    // A partition wall of whatever metal plate comes in, and the furniture
    // a player can build, alongside what the map placed.
    let steel = ("partition_wall".to_string(), "steel".to_string());
    assert!(had.structures.contains(&steel));
    for id in ["locker", "workbench"] {
        let built = had.furniture.iter().filter(|(f, _)| f == id);
        assert!(built.count() >= 1, "{id}");
    }
    // And every kind of cable: on the ship, laid, mended or switched.
    for kind in world.content().cables() {
        assert!(
            had.cables.iter().any(|(c, _)| *c == kind.id),
            "nothing gives {}",
            kind.id
        );
    }
}

#[test]
fn a_construction_with_nowhere_to_stand_or_no_tool_is_not_built() {
    let world = common::start_world(1);
    let had = everything_that_can_be_had(&world);
    let levels = levels(&world, &had);
    let wall = world
        .content()
        .constructions()
        .iter()
        .find(|c| c.id == "partition_wall");
    let mut nowhere = wall.unwrap().clone();
    assert!(build_works(&world, &had, &levels, &nowhere));
    nowhere.on = vec!["lawn".into()];
    assert!(!build_works(&world, &had, &levels, &nowhere));
    let mut beyond = wall.unwrap().clone();
    beyond.needs = Levels::from([("PRY".to_string(), 9)]);
    assert!(!build_works(&world, &had, &levels, &beyond));
}

#[test]
fn the_search_starts_small_and_finds_more_than_it_starts_with() {
    let world = common::start_world(1);
    let start = on_the_ship(&world);
    assert!(start.has_item("screwdriver") && !start.has_item("welding_torch"));
    let all = everything_that_can_be_had(&world);
    assert!(
        all.has_item("welding_torch"),
        "made at the end of a long chain"
    );
    let cut = ("damaged_door".to_string(), "aluminium_alloy".to_string());
    assert!(all.structures.contains(&cut), "a cut door, by recipe");
    // The jammed cabin door, levered open once a pry bar is made.
    let pried = all.structures.iter().filter(|(s, _)| s == "door_open");
    assert!(pried.count() >= 1);
    assert!(all.size() > start.size());
}

#[test]
fn a_craft_whose_tool_or_ingredient_cannot_be_had_is_reported() {
    let world = common::start_world(1);
    let had = everything_that_can_be_had(&world);
    let levels = levels(&world, &had);
    let shiv = world.content().crafts().iter().find(|c| c.id == "shiv");
    let mut beyond = shiv.unwrap().clone();
    beyond.needs = Levels::from([("PRY".to_string(), 9)]);
    beyond.uses[0].item = "unobtainium".into();
    assert!(!craft_works(&world, &had, &levels, &beyond));
    assert_eq!(
        why_not(&world, &had, &levels, &beyond),
        r#"shiv: no ["PRY 9"], nothing gives ["unobtainium"]"#
    );
}
