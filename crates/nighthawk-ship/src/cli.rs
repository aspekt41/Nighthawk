//! The `nighthawk-ship` command: what each subcommand does, written so
//! tests can run it with any arguments and read what it prints.

use std::io::Write;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use rusqlite::types::ValueRef;

use crate::files::{self, Fallible};

/// How to use the command, printed for `help` or a mistake.
pub const USAGE: &str = "\
nighthawk-ship: ask a Nighthawk map or save questions, as a database

usage: nighthawk-ship [--data DIR] COMMAND FILE ...

FILE is a map (data/maps/*.json), a saved game (save.json) or a ship
database (*.db). JSON files are turned into a database in memory.

commands:
  sql FILE QUERY        run any SQL and print the rows
  find FILE TEXT        where is every item whose id has TEXT in it
  holding FILE TEXT     which furniture holds an item with TEXT in its id
  draw FILE DECK [QUERY]
                        draw a deck; the tiles QUERY returns (columns x
                        and y, and z if it has one) are marked
  export FILE OUT.db    write the database to a file
  tables FILE           list the tables and views, with their columns
  rewrite MAP.json [--layered]
                        print the map as the game would write it (what
                        an editor saves): the same map, tidied; with
                        --layered, furniture, stock and items in layers

--data DIR picks the content folder a map needs (default: the repo's data/).
";

/// What a command that works on a database does with it and its other
/// arguments.
type Command = fn(&Connection, &[&str], &mut dyn Write) -> Fallible<()>;

/// The commands that open a ship as a database: each one's name, how many
/// arguments it takes after the file (at least, at most), and what it does.
const COMMANDS: [(&str, usize, usize, Command); 6] = [
    ("sql", 1, 1, |c, a, out| print_query(c, a[0], &[], out)),
    ("find", 1, 1, |c, a, out| print_query(c, FIND, a, out)),
    ("holding", 1, 1, |c, a, out| print_query(c, HOLDING, a, out)),
    ("draw", 1, 2, |c, a, out| {
        draw(c, a[0], a.get(1).copied(), out)
    }),
    ("export", 1, 1, |c, a, out| export(c, Path::new(a[0]), out)),
    ("tables", 0, 0, |c, _, out| print_query(c, TABLES, &[], out)),
];

/// Runs the command `args` (without the program's name), printing to `out`.
pub fn run(args: &[String], out: &mut dyn Write) -> Fallible<()> {
    let (data, args) = data_option(args)?;
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words[..] {
        ["help" | "--help" | "-h"] => Ok(write!(out, "{USAGE}")?),
        ["rewrite", file] => rewrite(Path::new(file), &data, false, out),
        ["rewrite", file, "--layered"] => rewrite(Path::new(file), &data, true, out),
        [name, file, ref rest @ ..] => command(name, rest.len())?(&open(file, &data)?, rest, out),
        _ => Err(not_understood()),
    }
}

/// The database command called `name` that takes `given` arguments.
fn command(name: &str, given: usize) -> Fallible<Command> {
    let fits = |(n, least, most, _): &&(&str, usize, usize, Command)| {
        *n == name && (*least..=*most).contains(&given)
    };
    let found = COMMANDS.iter().find(fits).ok_or_else(not_understood)?;
    Ok(found.3)
}

fn not_understood() -> Box<dyn std::error::Error> {
    format!("I don't understand that.\n\n{USAGE}").into()
}

/// Takes `--data DIR` off the front of the arguments, if it's there.
fn data_option(args: &[String]) -> Fallible<(PathBuf, &[String])> {
    match args {
        [flag, dir, rest @ ..] if flag == "--data" => Ok((PathBuf::from(dir), rest)),
        [flag] if flag == "--data" => Err("--data needs a folder".into()),
        _ => Ok((files::default_data_dir(), args)),
    }
}

fn open(file: &str, data: &Path) -> Fallible<Connection> {
    files::open(Path::new(file), data)
}

/// Every item whose id contains the text, and where it ultimately is.
const FIND: &str = "
SELECT id, kind, material, place, furniture_kind AS 'in', x, y, z
FROM item_places WHERE kind LIKE '%' || ?1 || '%' ORDER BY z, y, x, id";

/// Every piece of furniture holding a matching item, however deep inside.
const HOLDING: &str = "
SELECT f.id, f.kind, f.x, f.y, f.z, group_concat(p.kind, ', ') AS holding
FROM item_places p JOIN furniture f ON f.id = p.furniture
WHERE p.kind LIKE '%' || ?1 || '%'
GROUP BY f.id ORDER BY f.z, f.y, f.x";

/// Each table and view, and its columns.
const TABLES: &str = "
SELECT m.type, m.name, group_concat(c.name, ', ') AS columns
FROM sqlite_schema m JOIN pragma_table_info(m.name) c
WHERE m.type IN ('table', 'view') GROUP BY m.name ORDER BY m.type, m.name";

/// The rows a query gives: its column names, then each row as text.
pub fn query_rows(
    conn: &Connection,
    sql: &str,
    params: &[&str],
) -> Fallible<(Vec<String>, Vec<Vec<String>>)> {
    let mut statement = conn.prepare(sql)?;
    let names: Vec<String> = statement.column_names().map(str::to_string).collect();
    let n = names.len();
    let rows = statement.query_map(rusqlite::params_from_iter(params), |row| {
        (0..n).map(|i| row.get_ref(i).map(as_text)).collect()
    })?;
    // `collect` into a `Result` stops at the first row that fails.
    let rows = rows.collect::<Result<Vec<Vec<String>>, _>>()?;
    Ok((names, rows))
}

/// One value as it's printed: NULL as an empty cell.
fn as_text(value: ValueRef) -> String {
    match value {
        ValueRef::Null => String::new(),
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(r) => r.to_string(),
        ValueRef::Text(t) | ValueRef::Blob(t) => String::from_utf8_lossy(t).into_owned(),
    }
}

/// Prints a query's rows as a table with lined-up columns.
fn print_query(conn: &Connection, sql: &str, params: &[&str], out: &mut dyn Write) -> Fallible<()> {
    let (names, rows) = query_rows(conn, sql, params)?;
    let widths: Vec<usize> = (0..names.len())
        .map(|i| {
            let cells = rows.iter().map(|r| r[i].chars().count());
            cells.chain([names[i].chars().count()]).max().unwrap_or(0)
        })
        .collect();
    let line = |cells: &[String]| -> String {
        let padded = cells.iter().zip(&widths).map(|(c, w)| format!("{c:<w$}"));
        padded.collect::<Vec<_>>().join("  ").trim_end().to_string()
    };
    writeln!(out, "{}", line(&names))?;
    for row in &rows {
        writeln!(out, "{}", line(row))?;
    }
    writeln!(out, "({} rows)", rows.len())?;
    Ok(())
}

/// What a marked tile is drawn as, when it isn't a terminal that can show
/// it highlighted.
pub const MARK: char = '█';

/// Draws deck `deck`, marking every tile `query` returns.
fn draw(conn: &Connection, deck: &str, query: Option<&str>, out: &mut dyn Write) -> Fallible<()> {
    let z: i64 = deck
        .parse()
        .map_err(|_| format!("{deck} isn't a deck number"))?;
    let marks = match query {
        Some(sql) => marked(conn, sql, z)?,
        None => Vec::new(),
    };
    let (_, rows) = query_rows(conn, DRAW, &[deck])?;
    for row in &rows {
        let y: i64 = row[0].parse()?;
        let drawn: String = row[1]
            .chars()
            .zip(0..)
            .map(|(glyph, x)| if marks.contains(&(x, y)) { MARK } else { glyph })
            .collect();
        writeln!(out, "{drawn}")?;
    }
    writeln!(out, "({} tiles marked)", marks.len())?;
    Ok(())
}

/// Each row of a deck, drawn, in order.
const DRAW: &str = "
SELECT y, group_concat(glyph, '' ORDER BY x) FROM glyphs
WHERE z = CAST(?1 AS INTEGER) GROUP BY y ORDER BY y";

/// The `(x, y)` of every tile on deck `z` that `sql` returns. A query
/// without a `z` column marks the tiles on every deck.
fn marked(conn: &Connection, sql: &str, z: i64) -> Fallible<Vec<(i64, i64)>> {
    let mut statement = conn.prepare(sql)?;
    let column = |name: &str| statement.column_index(name).ok();
    let (Some(x), Some(y)) = (column("x"), column("y")) else {
        return Err("a draw query needs columns named x and y".into());
    };
    let deck = column("z");
    let rows = statement.query_map([], |row| {
        let on_deck = match deck {
            Some(i) => row.get::<_, i64>(i)? == z,
            None => true,
        };
        Ok(on_deck.then_some((row.get(x)?, row.get(y)?)))
    })?;
    let rows = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(rows.into_iter().flatten().collect())
}

/// Writes the whole database to `to`, which must not exist yet.
fn export(conn: &Connection, to: &Path, out: &mut dyn Write) -> Fallible<()> {
    if to.exists() {
        return Err(format!("{} already exists", to.display()).into());
    }
    let path = to.to_str().ok_or("the file name isn't valid text")?;
    conn.execute("VACUUM INTO ?1", [path])?;
    writeln!(out, "wrote {}", to.display())?;
    Ok(())
}

/// Loads a map and writes it out again, keeping its legend characters.
fn rewrite(file: &Path, data: &Path, layered: bool, out: &mut dyn Write) -> Fallible<()> {
    let text = files::read(file)?;
    let map = nighthawk_sim::parse_map(&text, &files::content(data)?)?;
    let write = match layered {
        true => nighthawk_sim::write_layered_map,
        false => nighthawk_sim::write_map,
    };
    write!(out, "{}", write(&map, Some(&text))?)?;
    Ok(())
}
