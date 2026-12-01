//! Writing maps back out (`write_map`): every shipped map, written and
//! loaded again, is exactly the map it was, whether or not the writer
//! is shown the text it came from.

mod common;

use std::fs;

use nighthawk_sim::{World, write_map};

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
