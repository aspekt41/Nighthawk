# Map and save storage: an experiment

The owner's question (2026-12-01): would maps and saves be better in
something like SQLite, with a level editor? Today's map files repeat
themselves (a legend entry per differently stocked locker, a layer of
rows per kind of thing), every deck must be the same size, and you can't
ask "which squares have bikes on them?" or "which lockers hold laser
cutters?". Then, mid-way: "you don't have to use SQLite… if we go SQL, go
direct to and from the in-software representation, and have a tool to
edit the level. Maybe a level editor built into the game itself?"

This branch tried the options and kept what worked. Nothing here is
decided: the choices are the owner's (see "Decisions to make").

## What was built

| Piece | Where | What it does |
|---|---|---|
| Ship database | `crates/nighthawk-ship` | Loads a map, a save or a `.db` into SQLite in memory, **straight from the sim's data in memory** (no JSON in between), and answers SQL. `find`, `holding`, `draw` (marks the tiles a query returns), `sql`, `tables`, `export`, `rewrite`. Read-only: it never writes a map or save. |
| Map writer | `map_file/write.rs` (sim, pure) | `write_map(&LoadedMap, like)` turns a map in memory back into map-file text. Given the text it came from, it keeps its legend characters, so a one-tile edit is a one-row diff. |
| Edit operations | `map_file/edit.rs` (sim, pure) | Set a tile's structure, material or cable; add and remove furniture; put items on floors and in furniture; move the start; change a deck's air. Each checks what the loader checks. |
| In-game level editor | `crates/nighthawk-tui/src/editor*` | `--edit SHIP` or `e` on the title menu: paint, erase, turn, find (with `n`/`N` across decks), undo, save, and play-test the edited map with `T`. |
| Layered maps | `map_file/layers.rs` | `rows` say only what each tile is; furniture is drawn on its own layer; each piece's contents and each tile's items are listed by `[column, row]`. Old maps load unchanged. |
| Ships of any shape | `map_file/shape.rs`, `Map::is_outer_hull` | A structure can be `outside` (deep space). A map naming one can have decks of different sizes at their own `origin`; the hull beside space loses heat as the map's edge does. The *Shuttle Kestrel* (`data/maps/shuttle.json`) shows it. |

## What the measurements say

Measured in release builds on the cloud container, 2026-12-01.

**Saves are not slow, and they shrink well.** The Nighthawk's save is
2.8 MB of pretty JSON but takes 3 ms to write and 6 ms to read. Gzipped
it's 32–44 KB, smaller than the binary alternative:

| Nighthawk save | Size | Notes |
|---|---|---|
| Pretty JSON (today) | 2,822 KB | 6 ms to load |
| Compact JSON | 1,152 KB | 4 ms |
| Compact JSON, gzip | 32 KB new, 44 KB after 8 h | 5 ms to unzip and load |
| postcard (binary) | 391 KB | doesn't even round-trip: serde's optional fields need a self-describing format |
| SQLite tables (`export`) | 700 KB (93 KB gzipped) | 37 ms to build |

So speed and size don't call for SQLite. `bincode` is unmaintained
(RUSTSEC-2025-0141) and `postcard` can't read this `World` back, so a
binary format would cost work for less than gzip gives.

**Queries don't need SQLite as the storage.** Loading the Nighthawk into
an in-memory database takes under 40 ms, from the map or a save, so
"which lockers hold power cells?" works today on files that stay JSON:

```sh
cargo run -q -p nighthawk-ship -- holding data/maps/nighthawk.json power_cell   # 14 pieces
cargo run -q -p nighthawk-ship -- draw data/maps/aft_ring.json 0 \
    "SELECT x, y, z FROM item_places WHERE kind = 'scrap'"
```

The editor's own find (`/laser_cutter`, then `n`) answers the same kind of
question inside the game, without SQL.

**The map format had a real limit, which a test found.** Making 400
random edits to each shipped map and saving showed that a piece of
furniture two tiles wide standing on two different floors (or with a
scrap on one of its tiles) can't be drawn: one character says everything
about a tile, so the loader cuts the piece in two. This is the owner's
"layers" complaint, made concrete. The layered format lifts it: every
random-edit map now saves and loads as exactly the same map, and
`write_map` switches to layers by itself when it must.

| Map | As drawn | Rewritten (same layout) | In layers |
|---|---|---|---|
| `aft_ring.json` | 4.5 KB | 4.3 KB | 4.6 KB |
| `nighthawk.json` (before D93) | 30.1 KB, 112 legend entries | 30.4 KB | 39.0 KB, 71 legend entries (28 + 43 furniture): the file shipped since D93 |
| `shuttle.json` | 1.3 KB | byte for byte the same | (already layered) |

Layers trade a few KB (furniture tiles are drawn twice: floor in `rows`,
piece in `furniture`) for no per-locker legend entries and no shapes
that can't be drawn.

## SQLite as the source of truth: why not (yet)

- **Git.** A `.db` is a binary file: no diffs to review, no merging two
  branches' edits, no blame. Map text gets all three.
- **Agents and hand edits.** Maps are edited as text by people and AI
  agents today. A database needs a tool for every change.
- **What it would buy is available without it.** Queries come from the
  in-memory database above; the editor removes the need to hand-edit
  rows; the layered format removes the duplication.
- **What it would cost.** Two sources of truth for a while, a migration
  per schema change, and opacity the owner flagged as a worry.

If maps grew to the point where loading them as text took noticeable time,
or several people edited one ship at once, that would change the answer.
At 30 KB and a few milliseconds, neither is close.

## Decided (D93, the owner, 2026-12-01)

1. **Map and save files stay JSON text** (D17, D23 unchanged), with
   the ship database as a read-only tool beside them.
2. **The Nighthawk is in the layered format** (since superseded: see
   "Ids only" below). It was converted with
   `nighthawk-ship rewrite data/maps/nighthawk.json --layered` and loads
   as exactly the same map (all 824 pieces of furniture and 21 floor
   items, the same state hash). The old layout still loads; the starting
   ship and test maps keep it.
3. **The in-game level editor stays**, as the way to make ships.
4. **Ships of any shape stay** (`outside`, `origin`; save version 38,
   37 still loads). The *Shuttle Kestrel* is a demo of them.
5. **Gzip saves later**, when save size starts to matter (the
   Nighthawk's save is 2.8 MB of JSON today).

## Ids only, and a tile set (D94, the owner, 2026-12-01)

"The Unicode characters used to represent the furniture and walls are in
the map file, which is weird because the simulation doesn't care what
character displays something… a standard object id system… a tile set for
the TUI." So:

- **Maps say what's where in ids alone.** Each deck's `tiles` are rows of
  runs (`["bulkhead", 3]`, `["deck_plating", 2, "bone"]`), its `cable` the
  same with `null` for none, and its `furniture` and `items` lists by
  `[column, row]`. No legend and no characters. All three shipped ships
  were converted with `nighthawk-ship rewrite` and load as exactly the
  same maps (the Nighthawk's 824 pieces, the same state hash). The
  Nighthawk's file grew from 39 KB (layers) to 106 KB: ids are longer
  than characters, which is the price of a file that names things.
- **The game writes only this format**, and the shipped files must be
  exactly what it writes (a test checks), so a save from the editor of an
  unchanged map changes nothing, and an edit changes the rows and lines it
  touches. Random edits on every ship still save and load as the same map.
- **Drawn maps still load**, for tests that sketch rooms in a few lines.
- **Glyphs, colours and action keys move out of the sim's content** into
  the terminal's tile set and keymap (`data/tui/`), so saves no longer
  carry them and the TUI can draw things differently without touching
  any map or save.

## Things the editor showed (follow-ups)

From building the editor on the edit API:

- The first save of a hand-written map reflows its legend (one entry per
  line); later saves give small diffs. Rewriting the shipped maps once
  would make every later diff small.
- There's no `turn_furniture` or `move_furniture`; the editor removes and
  re-adds the piece, copying its contents and condition.
- New items are built by the editor (`Item::new` plus filling cells);
  the sim could offer "an item as a map file means it".
- Undo keeps whole-map copies, about 0.7 MB each on the Nighthawk (it
  includes the content). Fine for 50 steps; a smaller undo would store
  only the map.

## Sources (checked 2026-12-01)

- [rusqlite](https://crates.io/crates/rusqlite): 0.43.0 is current;
  `bundled` compiles SQLite in, so no system library is needed.
- [RUSTSEC-2025-0141](https://rustsec.org/advisories/RUSTSEC-2025-0141.html):
  bincode is unmaintained; postcard, bitcode, rkyv and wincode are the
  suggested replacements.
- [SQLite as an application file format](https://sqlite.org/appfileformat.html):
  the case for it (atomic saves, queries); its cost for files kept in git
  is the one above.
