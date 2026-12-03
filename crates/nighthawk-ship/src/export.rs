//! Writing a [`Ship`] into the tables of `schema.sql`.

use nighthawk_sim::{Content, Item, Pos};
use rusqlite::{Connection, Result, Transaction, params};

use crate::ship::Ship;

/// The tables and views, as SQL. `include_str!` pastes the file's text in
/// at compile time, so the program needs no file beside it to run.
pub const SCHEMA: &str = include_str!("schema.sql");

/// SQLite's "application id" for a ship database: the letters `NHWK` as
/// one number, so tools like `file` can tell what the file is.
pub const APPLICATION_ID: u32 = 0x4E48_574B;

/// The database layout's version, stored as SQLite's `user_version`.
/// Version 2 moved the glyphs out of the content's tables into
/// `kind_glyphs`, read from the terminal game's tile set.
pub const SCHEMA_VERSION: u32 = 2;

/// How the terminal game's tile set draws one kind of thing: a row of
/// `kind_glyphs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindGlyph {
    /// `"structure"`, `"furniture"`, `"item"` or `"cable"`.
    pub kind: &'static str,
    /// The content id, like `"bulkhead"`.
    pub id: String,
    pub glyph: String,
}

/// A new in-memory database holding `ship`, drawn with `glyphs`: quick to
/// make, and gone when it's dropped. `VACUUM INTO` writes it to a file.
pub fn in_memory(ship: &Ship, glyphs: &[KindGlyph]) -> Result<Connection> {
    let mut conn = Connection::open_in_memory()?;
    write(&mut conn, ship, glyphs)?;
    Ok(conn)
}

/// Creates the tables in an empty database and fills them from `ship` and
/// `glyphs`, all in one transaction: if anything fails, nothing is
/// written.
pub fn write(conn: &mut Connection, ship: &Ship, glyphs: &[KindGlyph]) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(SCHEMA)?;
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    // Each table in turn. A list of functions keeps this short: every one
    // takes the same arguments, so they share one type, `Step`.
    type Step = fn(&Transaction, &Ship) -> Result<()>;
    let steps: [Step; 8] = [
        write_ship,
        write_materials,
        write_structures,
        write_kinds,
        write_decks,
        write_tiles,
        write_furniture,
        write_items,
    ];
    for step in steps {
        step(&tx, ship)?;
    }
    write_glyphs(&tx, glyphs)?;
    tx.commit()
}

/// How the tile set draws each kind of thing.
fn write_glyphs(tx: &Transaction, glyphs: &[KindGlyph]) -> Result<()> {
    let mut add = tx.prepare("INSERT INTO kind_glyphs VALUES (?1, ?2, ?3)")?;
    for g in glyphs {
        add.execute(params![g.kind, g.id, g.glyph])?;
    }
    Ok(())
}

fn write_ship(tx: &Transaction, ship: &Ship) -> Result<()> {
    let Pos { x, y, z } = ship.player;
    tx.execute(
        "INSERT INTO ship VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            ship.id,
            ship.name,
            ship.source.as_str(),
            x,
            y,
            z,
            ship.seconds
        ],
    )?;
    let mut line = tx.prepare("INSERT INTO intro VALUES (?1, ?2)")?;
    for (n, text) in ship.intro.iter().enumerate() {
        line.execute(params![n, text])?;
    }
    Ok(())
}

/// The content's materials, so queries can use their ids and names.
fn write_materials(tx: &Transaction, ship: &Ship) -> Result<()> {
    let mut add = tx.prepare("INSERT INTO materials VALUES (?1, ?2)")?;
    for m in ship.content.materials() {
        add.execute(params![m.id, m.name])?;
    }
    Ok(())
}

/// The content's structures, with what each tile of one is like.
fn write_structures(tx: &Transaction, ship: &Ship) -> Result<()> {
    let mut add = tx.prepare("INSERT INTO structure_kinds VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
    for s in ship.content.structures() {
        let tile = s.tile();
        let (walk, air, sight) = (tile.is_walkable(), tile.holds_air(), tile.blocks_sight());
        add.execute(params![s.id, s.name, s.material, walk, air, sight])?;
    }
    Ok(())
}

/// The content's kinds of furniture, item and cable.
fn write_kinds(tx: &Transaction, ship: &Ship) -> Result<()> {
    let content = ship.content;
    let mut add = tx.prepare("INSERT INTO furniture_kinds VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
    for f in content.furniture() {
        let [w, h] = f.size;
        add.execute(params![f.id, f.name, f.material, w, h, f.holds_ml])?;
    }
    let mut add = tx.prepare("INSERT INTO item_kinds VALUES (?1, ?2, ?3, ?4)")?;
    for i in content.item_types() {
        add.execute(params![i.id, i.name, i.material, i.volume_ml])?;
    }
    let mut add = tx.prepare("INSERT INTO cable_kinds VALUES (?1, ?2)")?;
    for c in content.cables() {
        add.execute(params![c.id, c.name])?;
    }
    Ok(())
}

fn write_decks(tx: &Transaction, ship: &Ship) -> Result<()> {
    let map = ship.map;
    let mut add = tx.prepare("INSERT INTO decks VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
    for (z, name) in ship.deck_names.iter().enumerate() {
        let air = ship.deck_air.get(z);
        let pressure = air.map(|a| a.pressure_percent);
        // In vacuum a temperature means nothing.
        let celsius = air.filter(|a| a.pressure_percent > 0).map(|a| a.celsius);
        add.execute(params![
            z,
            name,
            map.width(),
            map.height(),
            pressure,
            celsius
        ])?;
    }
    Ok(())
}

fn write_tiles(tx: &Transaction, ship: &Ship) -> Result<()> {
    let (map, content) = (ship.map, ship.content);
    let survey = map.survey();
    let mut add = tx.prepare(
        "INSERT INTO tiles VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )?;
    for p in map.positions() {
        let structure = map
            .structure_index(p)
            .map(|s| &content.structures()[usize::from(s)]);
        let material = map
            .material_index(p)
            .map(|m| &content.materials()[usize::from(m)]);
        let cable = map
            .cable_at(p)
            .map(|c| &content.cables()[usize::from(c)].id);
        let air = map.air(p).filter(|mix| mix.total() > 0);
        let mk = air.and(map.temperature(p));
        add.execute(params![
            p.x,
            p.y,
            p.z,
            structure.map(|s| &s.id),
            material.map(|m| &m.id),
            cable,
            map.condition(p),
            map.cable_condition(p),
            survey.number_at(p),
            air.map(|a| a.o2),
            air.map(|a| a.n2),
            air.map(|a| a.co2),
            mk,
        ])?;
    }
    Ok(())
}

fn write_furniture(tx: &Transaction, ship: &Ship) -> Result<()> {
    let content = ship.content;
    let mut add =
        tx.prepare("INSERT INTO furniture VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
    for (id, piece) in ship.furniture.iter().enumerate() {
        let Pos { x, y, z } = piece.at;
        add.execute(params![
            id,
            content.furniture()[usize::from(piece.kind)].id,
            content.materials()[usize::from(piece.material)].id,
            x,
            y,
            z,
            piece.turned,
            piece.stored_j,
            piece.condition,
        ])?;
    }
    Ok(())
}

/// Where an item is, as the `items` table's place columns say it.
#[derive(Clone, Copy)]
enum Place {
    Floor(Pos),
    Furniture(usize),
    Pocket(i64, usize),
    Slot(i64),
    Worn(usize),
}

/// The place columns `(x, y, z, furniture, parent, pocket, worn)`, each
/// `None` (SQL `NULL`) unless this place uses it.
type Columns = (
    Option<i32>,
    Option<i32>,
    Option<i32>,
    Option<usize>,
    Option<i64>,
    Option<usize>,
    Option<usize>,
);

impl Place {
    fn columns(self) -> Columns {
        match self {
            Place::Floor(p) => (Some(p.x), Some(p.y), Some(p.z), None, None, None, None),
            Place::Furniture(f) => (None, None, None, Some(f), None, None, None),
            Place::Pocket(parent, n) => (None, None, None, None, Some(parent), Some(n), None),
            Place::Slot(parent) => (None, None, None, None, Some(parent), None, None),
            Place::Worn(n) => (None, None, None, None, None, None, Some(n)),
        }
    }
}

fn write_items(tx: &Transaction, ship: &Ship) -> Result<()> {
    let mut items = Items {
        tx,
        content: ship.content,
    };
    for floor in ship.floor_items {
        items.add(&floor.item, Place::Floor(floor.at))?;
    }
    for (id, piece) in ship.furniture.iter().enumerate() {
        for item in &piece.contents {
            items.add(item, Place::Furniture(id))?;
        }
    }
    for (n, item) in ship.worn.iter().enumerate() {
        items.add(item, Place::Worn(n))?;
    }
    Ok(())
}

/// What adding items needs, kept together so the recursive `add` takes
/// few arguments.
struct Items<'a> {
    tx: &'a Transaction<'a>,
    content: &'a Content,
}

impl Items<'_> {
    /// Adds `item` at `place`, then everything inside it, depth first, so
    /// a holder always gets a smaller id than what it holds.
    fn add(&mut self, item: &Item, place: Place) -> Result<()> {
        let kind = &self.content.item_types()[usize::from(item.kind)].id;
        let material = &self.content.materials()[usize::from(item.material)].id;
        let (x, y, z, furniture, parent, pocket, worn) = place.columns();
        self.tx.execute(
            "INSERT INTO items (kind, material, charge_j, o2_ml, is_on,
                x, y, z, furniture, parent, pocket, worn)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                kind,
                material,
                item.charge_j,
                item.o2_ml,
                item.on,
                x,
                y,
                z,
                furniture,
                parent,
                pocket,
                worn
            ],
        )?;
        let id = self.tx.last_insert_rowid();
        for (n, pocket) in item.pockets.iter().enumerate() {
            for inner in pocket {
                self.add(inner, Place::Pocket(id, n))?;
            }
        }
        match &item.cell {
            Some(cell) => self.add(cell, Place::Slot(id)),
            None => Ok(()),
        }
    }
}
