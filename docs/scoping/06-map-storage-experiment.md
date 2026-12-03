# Map and save storage: an experiment

Owner's question (2026-12-01): would maps and saves be better in SQLite, with a level editor? Complaints: map files repeat themselves (a legend entry per differently stocked locker, a row layer per kind of thing), every deck must be the same size, and you can't query ("which lockers hold laser cutters?"). The owner added: no need for SQLite; if SQL, go direct to and from the in-memory representation, with a level editor, maybe in the game. This branch tried the options; the owner decided (D93, D94).

## What was built

| Piece | Where | What it does |
|---|---|---|
| Ship database | `crates/nighthawk-ship` | Loads a map, save or `.db` into in-memory SQLite straight from the sim's data (no JSON between); `find`, `holding`, `draw`, `sql`, `tables`, `export`, `rewrite`. Read-only, never writes a map or save |
| Map writer | `map_file/write.rs` (sim, pure) | `write_map(&LoadedMap, like)` turns a map back to text; keeps the source's legend characters so a one-tile edit is a one-row diff |
| Edit operations | `map_file/edit.rs` (sim, pure) | Set tile structure/material/cable; add/remove furniture; items on floors and in furniture; move start; change a deck's air; each checks what the loader checks |
| Level editor | `crates/nighthawk-tui/src/editor*` | `--edit SHIP` or `e` on title menu: paint, erase, turn, find (`n`/`N` across decks), undo, save, play-test with `T` |
| Layered maps | `map_file/layers.rs` | `rows` say only what each tile is; furniture on its own layer; contents and tile items listed by `[column, row]`; old maps load unchanged |
| Ships of any shape | `map_file/shape.rs`, `Map::is_outer_hull` | `outside` structure (deep space); decks of different sizes at their own `origin`; hull beside space loses heat like the map edge. Demo: *Shuttle Kestrel* (`data/maps/shuttle.json`) |

## Measurements (release, cloud container, 2026-12-01)

**Saves are fast and gzip well.** Nighthawk save:

| Format | Size | Notes |
|---|---|---|
| Pretty JSON (today) | 2,822 KB | 3 ms write, 6 ms load |
| Compact JSON | 1,152 KB | 4 ms |
| Compact JSON + gzip | 32 KB new, 44 KB after 8 h | 5 ms |
| postcard | 391 KB | doesn't round-trip (serde optional fields need a self-describing format) |
| SQLite tables (`export`) | 700 KB (93 KB gzipped) | 37 ms to build |

Speed and size don't call for SQLite. `bincode` is unmaintained (RUSTSEC-2025-0141) and postcard can't read this `World`.

**Queries don't need SQLite storage:** loading the Nighthawk into in-memory SQLite takes under 40 ms from a map or save (`cargo run -q -p nighthawk-ship -- holding data/maps/nighthawk.json power_cell` gives 14 pieces; `draw FILE 0 "SELECT x, y, z FROM item_places WHERE kind = 'scrap'"`). The editor's find (`/laser_cutter`, `n`) answers the same inside the game.

**The old map format had a real limit** (found by 400 random edits per shipped map): a two-tile-wide furniture piece on two different floors, or with scrap on one tile, can't be drawn (one character says everything about a tile, so the loader cuts the piece in two). Layers lift it: every random-edit map saves and loads as the same map; `write_map` switches to layers by itself when needed.

| Map | As drawn | Rewritten | Layers |
|---|---|---|---|
| `aft_ring.json` | 4.5 KB | 4.3 KB | 4.6 KB |
| `nighthawk.json` (before D93) | 30.1 KB, 112 legend entries | 30.4 KB | 39.0 KB, 71 entries (28 + 43 furniture) |
| `shuttle.json` | 1.3 KB | identical | already layered |

## SQLite as source of truth: not (yet)

- **Git:** a `.db` is binary: no diffs, merges or blame.
- **Agents and hand edits:** maps are edited as text today; a database needs a tool per change.
- **Benefits available without it:** queries via in-memory database, no hand-editing via the editor, no duplication via layers.
- **Costs:** two sources of truth for a while, a migration per schema change, opacity (an owner worry).
- Would change if text loading became slow or several people edited one ship at once; at 30 KB and a few ms neither is close.

## Decided (D93, owner, 2026-12-01)

1. **Map and save files stay JSON text** (D17, D23 unchanged); the ship database is a read-only tool beside them.
2. **Nighthawk in layered format** (since superseded by "ids only"): converted with `nighthawk-ship rewrite data/maps/nighthawk.json --layered`; same map (824 furniture, 21 floor items, same state hash). Old layout still loads; starting ship and test maps keep it.
3. **The in-game level editor stays** as the way to make ships.
4. **Ships of any shape stay** (`outside`, `origin`; save version 38, 37 still loads); Shuttle Kestrel is a demo.
5. **Gzip saves later**, when size matters (Nighthawk save 2.8 MB JSON today).

## Ids only, and a tile set (D94, owner, 2026-12-01)

Owner: map files carry Unicode characters for furniture and walls though the sim doesn't care how things display; wanted a standard object id system and a TUI tile set.
- **Maps say what's where in ids alone:** each deck's `tiles` rows are runs (`["bulkhead", 3]`, `["deck_plating", 2, "bone"]`), `cable` the same with `null` for none, `furniture` and `items` lists by `[column, row]`; no legend, no characters. All three ships converted with `nighthawk-ship rewrite`, loading as the same maps (824 pieces, same state hash). Nighthawk file grew 39 KB to 106 KB (ids are longer than characters).
- **The game writes only this format**; shipped files must equal what it writes (a test checks), so an unchanged editor save changes nothing and an edit changes only touched rows. Random edits on every ship still round-trip.
- **Drawn maps still load**, for tests sketching rooms.
- **Glyphs, colours and action keys moved out of sim content** into the TUI's tile set and keymap (`data/tui/`); saves no longer carry them.

## Follow-ups the editor showed

- First save of a hand-written map reflows its legend; later diffs are small (rewriting shipped maps once fixes this).
- No `turn_furniture` or `move_furniture`: the editor removes and re-adds the piece, copying contents and condition.
- The editor builds new items itself (`Item::new` plus filling cells); the sim could offer "an item as a map file means it".
- Undo keeps whole-map copies (~0.7 MB each on the Nighthawk, includes content); fine for 50 steps; storing only the map would be smaller.

## Sources (checked 2026-12-01)

- [rusqlite](https://crates.io/crates/rusqlite): 0.43.0 current; `bundled` compiles SQLite in.
- [RUSTSEC-2025-0141](https://rustsec.org/advisories/RUSTSEC-2025-0141.html): bincode unmaintained; postcard, bitcode, rkyv, wincode suggested.
- [SQLite as an application file format](https://sqlite.org/appfileformat.html): the case for it (atomic saves, queries); cost for git-kept files is above.
