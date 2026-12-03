//! One view of a ship, whichever way it came: a map as drawn, or a game in
//! progress. The database is written from this, so maps and saves share
//! one exporter.

use nighthawk_sim::{Content, DeckAir, FloorItem, Item, LoadedMap, Map, Piece, Pos, World};

/// Where a ship came from, which decides what the database can say about
/// it (a map has a starting air per deck; a save has the air it has now).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Map,
    Save,
}

impl Source {
    /// The name the `ship` table's `source` column uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Map => "map",
            Source::Save => "save",
        }
    }
}

/// Borrowed parts of a ship. Borrowing (`&'a`) means making one copies
/// nothing: it only points into the map or world it was made from.
pub struct Ship<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub source: Source,
    pub deck_names: Vec<&'a str>,
    pub map: &'a Map,
    pub content: &'a Content,
    pub player: Pos,
    pub seconds: u64,
    pub intro: &'a [String],
    pub floor_items: &'a [FloorItem],
    pub furniture: &'a [Piece],
    pub worn: &'a [Item],
    /// Each deck's starting air, for a map; a save has none (the air it
    /// has now is in every tile).
    pub deck_air: &'a [DeckAir],
}

impl<'a> Ship<'a> {
    /// A map as drawn, before anyone plays it.
    pub fn from_map(loaded: &'a LoadedMap) -> Self {
        Ship {
            id: &loaded.id,
            name: &loaded.name,
            source: Source::Map,
            deck_names: loaded.deck_names.iter().map(String::as_str).collect(),
            map: &loaded.map,
            content: &loaded.content,
            player: loaded.player_start,
            seconds: 0,
            intro: &loaded.intro,
            floor_items: &loaded.floor_items,
            furniture: &loaded.furniture,
            worn: &loaded.worn,
            deck_air: &loaded.deck_air,
        }
    }

    /// A game in progress. A save doesn't keep the map's id or name, so
    /// the database calls it `"save"`.
    pub fn from_world(world: &'a World) -> Self {
        let decks = 0..world.map().depth();
        Ship {
            id: "save",
            name: "A game in progress",
            source: Source::Save,
            deck_names: decks.map(|z| world.deck_name(z)).collect(),
            map: world.map(),
            content: world.content(),
            player: world.player(),
            seconds: world.seconds(),
            intro: &[],
            floor_items: world.floor_items(),
            furniture: world.furniture(),
            worn: world.worn(),
            deck_air: &[],
        }
    }
}
