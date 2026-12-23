//! How the browser shows things: its tile set (`data/web/tiles.json`) and
//! its pictures (`data/web/art/*.svg`).
//!
//! The tile set says which picture and colour each content id has, the way
//! the terminal's `data/tui/tiles.json` gives each a character. It's
//! checked when the server starts, so a new kind of content can't be
//! forgotten: every id needs a picture, and every picture must exist.

use std::collections::BTreeMap;
use std::path::Path;

use nighthawk_api::content;
use nighthawk_sim::Content;
use serde::{Deserialize, Serialize};

/// `data/web/tiles.json`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TileSet {
    /// Your character.
    you: Tile,
    structures: BTreeMap<String, Tile>,
    furniture: BTreeMap<String, Tile>,
    items: BTreeMap<String, Tile>,
    /// For the list of what you can build; on the map, the power overlay
    /// draws its own lines.
    cables: BTreeMap<String, Tile>,
    /// The colour of each material, for whatever has none of its own.
    materials: BTreeMap<String, String>,
}

/// How one thing is drawn.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Tile {
    /// The name of a picture in `data/web/art/`, without `.svg`.
    art: String,
    /// Its colour, like `"#7fd4e8"`. Left out, it takes its material's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    colour: Option<String>,
    /// The picture this one is drawn over, in the colour of what the
    /// structure is made of: a lamp's wall, or the floor of a doorway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    on: Option<String>,
    /// Drawn as one wall with its neighbours that join too, with an edge
    /// only where it meets the deck.
    #[serde(default)]
    joins: bool,
    /// Drawn for a wall running left to right, and turned a quarter in one
    /// running up and down.
    #[serde(default)]
    turns: bool,
}

/// The tile set with every picture's text, as the JSON the pages ask for.
#[derive(Serialize)]
struct Art {
    tiles: TileSet,
    pictures: BTreeMap<String, String>,
}

/// Reads and checks the tile set and pictures in `data`'s `web/` folder,
/// and returns them as one piece of JSON.
pub fn load(data: &Path, things: &Content) -> Result<String, String> {
    let web = data.join("web");
    let text = content::read(&web.join("tiles.json")).map_err(|e| e.to_string())?;
    let tiles: TileSet =
        serde_json::from_str(&text).map_err(|e| format!("data/web/tiles.json: {e}"))?;
    check(&tiles, things).map_err(|e| format!("data/web/tiles.json: {e}"))?;
    let pictures = pictures(&web.join("art"), &tiles, things)?;
    serde_json::to_string(&Art { tiles, pictures }).map_err(|e| e.to_string())
}

/// Reads every picture `tiles` names from `folder`, checking each is as many
/// tiles in size as what it shows.
fn pictures(
    folder: &Path,
    tiles: &TileSet,
    things: &Content,
) -> Result<BTreeMap<String, String>, String> {
    let small = [&tiles.structures, &tiles.items, &tiles.cables];
    let small = small.into_iter().flat_map(BTreeMap::values);
    let small = small.chain([&tiles.you]);
    // Each name with its size: first the one-tile things and what they're
    // drawn over, then the furniture.
    let mut wanted: Vec<(&String, [u8; 2])> = small
        .flat_map(|tile| [Some(&tile.art), tile.on.as_ref()])
        .flatten()
        .map(|name| (name, [1, 1]))
        .collect();
    let furniture = things.furniture().iter();
    wanted.extend(furniture.map(|f| (&tiles.furniture[&f.id].art, f.size)));
    let mut pictures = BTreeMap::new();
    for (name, [width, height]) in wanted {
        let path = folder.join(format!("{name}.svg"));
        let picture = content::read(&path).map_err(|e| e.to_string())?;
        // A tile is 32 units in the drawing, and 64 pixels unless scaled.
        let [w, h] = [u32::from(width), u32::from(height)];
        let size = format!(
            r#"viewBox="0 0 {} {}" width="{}" height="{}""#,
            32 * w,
            32 * h,
            64 * w,
            64 * h
        );
        if !picture.contains(&size) {
            return Err(format!(
                "data/web/art/{name}.svg: should be {width} by {height} tiles: {size}"
            ));
        }
        pictures.insert(name.clone(), picture);
    }
    Ok(pictures)
}

/// Checks every kind of thing has a tile, and nothing else does.
fn check(tiles: &TileSet, things: &Content) -> Result<(), String> {
    let structures: Vec<_> = things.structures().iter().map(|s| &s.id).collect();
    same("structure", tiles.structures.keys(), &structures)?;
    let furniture: Vec<_> = things.furniture().iter().map(|f| &f.id).collect();
    same("furniture", tiles.furniture.keys(), &furniture)?;
    let items: Vec<_> = things.item_types().iter().map(|i| &i.id).collect();
    same("item", tiles.items.keys(), &items)?;
    let cables: Vec<_> = things.cables().iter().map(|c| &c.id).collect();
    same("cable", tiles.cables.keys(), &cables)?;
    let materials: Vec<_> = things.materials().iter().map(|m| &m.id).collect();
    same("material", tiles.materials.keys(), &materials)
}

/// Checks `listed` and `ids` are the same ids, in any order.
fn same<'a>(
    kind: &str,
    listed: impl Iterator<Item = &'a String> + Clone,
    ids: &[&String],
) -> Result<(), String> {
    if let Some(id) = ids.iter().find(|id| !listed.clone().any(|l| l == **id)) {
        return Err(format!("{kind} {id:?} has no entry"));
    }
    match listed.into_iter().find(|l| !ids.contains(l)) {
        Some(stray) => Err(format!("there's no {kind} {stray:?}")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn things() -> Content {
        content::load_content(&content::data_dir().unwrap()).unwrap()
    }

    /// What loading says after `change` to the tile set's text, with the
    /// pictures left out.
    fn error(change: impl Fn(String) -> String) -> String {
        let shipped = content::data_dir().unwrap().join("web/tiles.json");
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("web")).unwrap();
        let text = change(fs::read_to_string(shipped).unwrap());
        fs::write(dir.path().join("web/tiles.json"), text).unwrap();
        load(dir.path(), &things()).unwrap_err()
    }

    #[test]
    fn everything_shipped_has_a_picture() {
        let json = load(&content::data_dir().unwrap(), &things()).unwrap();
        let art: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(art["pictures"]["wall"].as_str().unwrap().contains("<svg"));
        assert_eq!(art["tiles"]["structures"]["bulkhead"]["art"], "wall");
        // What something's drawn over comes too.
        assert_eq!(art["tiles"]["structures"]["door_open"]["on"], "floor");
        assert!(art["pictures"]["floor"].is_string());
    }

    #[test]
    fn no_picture_is_left_over() {
        let data = content::data_dir().unwrap();
        let json = load(&data, &things()).unwrap();
        let art: serde_json::Value = serde_json::from_str(&json).unwrap();
        for file in fs::read_dir(data.join("web/art")).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap();
            assert!(art["pictures"][name].is_string(), "nothing uses {name}.svg");
        }
    }

    #[test]
    fn a_picture_must_be_as_big_as_what_it_shows() {
        let data = content::data_dir().unwrap().join("web");
        let text = fs::read_to_string(data.join("tiles.json")).unwrap();
        // A bunk covers two tiles, and a chair's picture is one.
        let wrong = text.replacen("\"art\": \"bunk\"", "\"art\": \"chair\"", 1);
        let tiles: TileSet = serde_json::from_str(&wrong).unwrap();
        let error = pictures(&data.join("art"), &tiles, &things()).unwrap_err();
        assert_eq!(
            error,
            "data/web/art/chair.svg: should be 2 by 1 tiles: \
             viewBox=\"0 0 64 32\" width=\"128\" height=\"64\""
        );
    }

    #[test]
    fn mistakes_name_the_file_and_the_thing() {
        let renamed = error(|t| t.replacen("\"bulkhead\"", "\"bulkhed\"", 1));
        assert_eq!(
            renamed,
            "data/web/tiles.json: structure \"bulkhead\" has no entry"
        );
        let stray = error(|t| {
            t.replacen(
                "\"items\": {",
                "\"items\": { \"hat\": { \"art\": \"wall\" },",
                1,
            )
        });
        assert_eq!(stray, "data/web/tiles.json: there's no item \"hat\"");
        assert!(error(|_| "{".into()).starts_with("data/web/tiles.json: "));
        assert!(error(|t| t).contains(".svg"), "the pictures are missing");
        let nothing = load(Path::new("/nowhere"), &things()).unwrap_err();
        assert!(nothing.contains("tiles.json"));
    }
}
