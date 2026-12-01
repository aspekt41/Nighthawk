//! Writing maps back out (`write_map`): every shipped map, written and
//! loaded again, is exactly the map it was, whether or not the writer
//! is shown the text it came from.

mod common;

use std::fs;

use nighthawk_sim::{DeckAir, Item, LoadedMap, Pos, World, write_layered_map, write_map};

/// Every shipped map's file name and text.
fn shipped_maps() -> Vec<(String, String)> {
    let dir = common::data_dir().join("maps");
    let mut maps: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read_to_string(&p).unwrap())
        })
        .collect();
    maps.sort();
    maps
}

#[test]
fn every_shipped_map_written_like_its_file_loads_as_the_same_map() {
    for (name, text) in shipped_maps() {
        let map = common::parse(&text);
        let written = write_map(&map, Some(&text)).unwrap();
        assert_eq!(common::parse(&written), map, "{name}");
    }
}

#[test]
fn every_shipped_map_written_from_scratch_loads_as_the_same_map() {
    for (name, text) in shipped_maps() {
        let map = common::parse(&text);
        let written = write_map(&map, None).unwrap();
        assert_eq!(common::parse(&written), map, "{name}");
    }
}

#[test]
fn writing_a_map_like_its_file_keeps_every_row_as_it_was() {
    for (name, text) in shipped_maps() {
        let written = write_map(&common::parse(&text), Some(&text)).unwrap();
        let rows = |t: &str| -> Vec<String> {
            let v: serde_json::Value = serde_json::from_str(t).unwrap();
            let decks = v["decks"].as_array().unwrap().iter();
            decks
                .flat_map(|d| d["rows"].as_array().unwrap().clone())
                .map(|r| r.to_string())
                .collect()
        };
        let (old, new) = (rows(&text), rows(&written));
        let changed = old.iter().zip(&new).position(|(a, b)| a != b);
        assert_eq!(changed, None, "{name}: a row changed");
        assert_eq!(old.len(), new.len(), "{name}");
    }
}

#[test]
fn a_game_on_a_written_map_plays_the_same() {
    let text = fs::read_to_string(common::data_dir().join("maps/aft_ring.json")).unwrap();
    let written = write_map(&common::parse(&text), None).unwrap();
    let mut a = common::start_world(7);
    let mut b = World::new(common::parse(&written), 7);
    for _ in 0..50 {
        assert_eq!(
            a.apply(nighthawk_sim::Command::Wait),
            b.apply(nighthawk_sim::Command::Wait)
        );
    }
    assert_eq!(a.state_hash(), b.state_hash());
}

/// A tiny random number source for the edit test: the same seed always
/// gives the same edits, without needing the game's own generator.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

/// A random number below `len`, as a content number.
fn pick(len: usize, dice: &mut Dice) -> u16 {
    dice.below(len) as u16
}

/// A new item of a random kind, in its own material.
fn any_item(map: &LoadedMap, dice: &mut Dice) -> Item {
    let types = map.content.item_types();
    let kind = pick(types.len(), dice);
    let own = &types[usize::from(kind)].material;
    Item::new(kind, map.content.material_index(own).unwrap(), types)
}

/// One kind of edit, at a random place.
type Edit = fn(&mut LoadedMap, Pos, &mut Dice);

/// Every kind of edit. Many are refused (furniture on a wall, say), which
/// is fine: a refused edit must change nothing.
const EDITS: [Edit; 10] = [
    |map, at, dice| {
        // Ladders must come in pairs, which one edit can't keep, so
        // leave them be.
        let s = pick(map.content.structures().len(), dice);
        let ladder = |s: u16| map.content.structures()[usize::from(s)].climb.is_some();
        let here = map.map.structure_index(at).unwrap();
        if !ladder(s) && !ladder(here) {
            let _ = map.set_structure(at, s);
        }
    },
    |map, at, dice| drop(map.set_material(at, pick(map.content.materials().len(), dice))),
    |map, at, dice| {
        let cable = pick(map.content.cables().len(), dice);
        let cable = if dice.below(3) > 0 { Some(cable) } else { None };
        drop(map.set_cable(at, cable));
    },
    |map, at, dice| {
        let kind = pick(map.content.furniture().len(), dice);
        drop(map.add_furniture(kind, at, dice.below(2) == 1));
    },
    |map, at, _| drop(map.remove_furniture(at)),
    |map, at, dice| drop(map.put_item(at, any_item(map, dice))),
    |map, at, _| drop(map.take_items(at)),
    |map, at, dice| drop(map.put_in_furniture(at, any_item(map, dice))),
    |map, at, _| drop(map.move_start(at)),
    |map, at, dice| {
        let air = DeckAir {
            pressure_percent: dice.below(201) as u32,
            celsius: dice.below(100) as i32 - 50,
        };
        drop(map.set_deck_air(at.z, air));
    },
];

/// One random edit, of any kind, anywhere.
fn random_edit(map: &mut LoadedMap, dice: &mut Dice) {
    let m = &map.map;
    let at = Pos::new(
        dice.below(m.width() as usize) as i32,
        dice.below(m.height() as usize) as i32,
        dice.below(m.depth() as usize) as i32,
    );
    EDITS[dice.below(EDITS.len())](map, at, dice);
}

/// Plays `edits` random edits on each shipped map with each seed, and
/// gives each result to `check`.
fn after_random_edits(edits: usize, mut check: impl FnMut(&str, u64, LoadedMap)) {
    for (name, text) in shipped_maps() {
        for seed in 1..=3 {
            let mut map = common::parse(&text);
            let mut dice = Dice(seed);
            for _ in 0..edits {
                random_edit(&mut map, &mut dice);
            }
            assert_ne!(
                map,
                common::parse(&text),
                "{name}: the edits changed something"
            );
            check(&text, seed, map);
        }
    }
}

#[test]
fn a_shipped_map_after_random_edits_saves_and_loads_as_the_same_map() {
    let mut fell_back = 0;
    after_random_edits(400, |text, seed, map| {
        for like in [Some(text), None] {
            let written = write_map(&map, like).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            let again = nighthawk_sim::parse_map(&written, &map.content);
            let again = again.unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            assert!(again == map, "seed {seed}: the map changed on saving");
            fell_back += usize::from(written.contains("furniture_legend"));
        }
    });
    // Some edits leave furniture on mixed floor, which `rows` alone can't
    // draw: those maps are written in layers instead.
    assert!(fell_back > 0);
}

#[test]
fn a_shipped_map_after_random_edits_saves_in_layers_as_the_same_map() {
    after_random_edits(400, |text, seed, map| {
        let written = write_layered_map(&map, Some(text)).unwrap();
        let again = nighthawk_sim::parse_map(&written, &map.content);
        assert!(again.unwrap() == map, "seed {seed}");
    });
}

#[test]
fn every_shipped_map_written_in_layers_loads_as_the_same_map_and_writes_the_same_again() {
    for (name, text) in shipped_maps() {
        let map = common::parse(&text);
        let layered = write_layered_map(&map, Some(&text)).unwrap();
        assert_eq!(common::parse(&layered), map, "{name}");
        // Written again like itself, a layered map's text doesn't change.
        assert_eq!(write_map(&map, Some(&layered)).unwrap(), layered, "{name}");
    }
}
