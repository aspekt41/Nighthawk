# Architecture

How the code is laid out, how a key press becomes a change in the world,
and where to put new things. [AGENTS.md](AGENTS.md) and
[CONTRIBUTING.md](CONTRIBUTING.md) have the rules; this is the map. The
decision log ([`docs/scoping/03-decisions.md`](docs/scoping/03-decisions.md))
says *why* things are this way: the `D<n>` numbers below point into it.

## The big picture

```text
 data/*.json ──read by──▶ nighthawk-tui ──text──▶ nighthawk-sim
 (content, maps)          (files, keys,           Content::load, parse_map
                           drawing, saves)        World::new(map, seed)
                                │                        │
              key ─▶ keys.rs ─▶ app.rs ── Command ──▶ World::apply
                                │                        │
              screen ◀─ ui.rs ◀─┴─ text.rs ◀── Vec<Event> ┘
```

Two crates in one Cargo workspace:

- **`crates/nighthawk-sim`** is the game: every rule, all the state, no
  I/O (D18). It never reads a file, the clock or the terminal. Front-ends
  hand it text (the content files, a map, a save) and a seed, send it
  `Command`s, and get `Event`s back.
- **`crates/nighthawk-tui`** is the terminal front-end (ratatui). It finds
  and reads `data/`, turns keys into commands, turns events into log
  lines, draws the screen, and reads and writes the save file.

## Content: everything is data (D43)

What exists in the game is JSON in `data/`, one folder per kind of
content. The sim only knows what each *field* means, never a particular
thing: no Rust outside tests may name an id like `"door"`
(`tests/new_content.rs` proves a whole new mechanic can be added in JSON).

| Folder | Module | What it is |
|---|---|---|
| `qualities/` | `quality.rs` | Tool qualities (LASER, SCREW, WRENCH…) and their levels |
| `actions/` | `action.rs` | Verbs in the interact menu (open, cut, repair, pick up…): reach, time, effect |
| `materials/` | `material.rs` | What things are made of, with real properties, tags (`metal`) and what works them |
| `structures/` | `structure.rs` | What a tile *is* (bulkhead, door, hull breach), as a few physical properties |
| `furniture/` | `furniture.rs` | Things standing on the floor, maybe several tiles across: lockers, chambers, a workbench |
| `cables/` | `wiring.rs` | Kinds of cable for the hidden wiring layer: whether each conducts (D76) |
| `items/` | `item.rs` (+ `power.rs`, `suit.rs`) | Things you carry and wear: pockets, qualities, cells, canisters |
| `recipes/` | `recipe.rs` | How a structure, furniture or cable becomes something else (cut, repair, smash, dismantle, flip) |
| `crafts/` | `craft.rs` | How items become items (the `C` screen) |
| `constructions/` | `construction.rs` | What you can build on a tile (the `B` screen) |
| `wear/` | `wear.rs` | What wears out while it runs, how fast, and the tools and parts that keep it going (D89) |
| `maps/` | `map_file.rs` (+ `map_file/wiring.rs`) | The ships: decks of rows, a legend (and each deck's own additions), items and furniture placed, and the wiring drawn over them. `aft_ring` starts a new game; `nighthawk` is the big ship, chosen with `--ship` (D91) |

Content says what a thing *is*, never how it looks or which key does it:
no glyphs, colours or keys (D94). Content ids are the names the sim and
the front-end share; the terminal front-end's tile set and action keys are
its own data, in `data/tui/` (see [The terminal front-end](#the-terminal-front-end)).

`content.rs` loads them all, in the order of `CONTENT_FOLDERS` (a kind may
refer only to kinds before it), into one `Content`. Each module has the
same shape:

- a content type deriving `Deserialize` with `deny_unknown_fields` (strict
  JSON, D17) and `JsonSchema` (so `data/schema/` is generated from it, D48);
- a `parse_*` function that checks every reference and value and returns an
  error naming the folder, file and entry;
- a `hash_into` that feeds every field into the state hash;
- in its tests, a small `test_*()` set that `Content::for_tests()` uses.

The `World` keeps its own copy of `Content` and saves it, so editing
`data/` never changes a game in progress (D35). Tiles, items and commands
refer to content by **number**: its place in the list (structure 3, item
type 12, action 5).

**Adding a new kind of content** touches only the sim: its own module, then
`content.rs` (`CONTENT_FOLDERS`, the `Content` struct, `parse`, `hash_into`,
`ContentError` and its `folder`/`Display`, the `minimal()` test helper and
`for_tests`), `schema.rs` (one more schema), `lib.rs` (`mod` and `pub
use`). The array destructuring in `parse`, `folder` and `data_schemas` means
the compiler points at every place you missed. Then regenerate the schemas
and add the folder to `data/README.md`.

## The world and its one door: `World::apply`

`world.rs` holds `World`: the map, the player, the clock (`seconds`), the
RNG streams, the meters, the content, floor items, furniture, what you
wear, what you've seen and the kinds of item you've ever carried. Every
field is saved (D23) and fed into `World::state_hash` (D22).

`World::apply(Command) -> Vec<Event>` is the **only** way the world
changes and the only place time passes (D7):

1. If you're blacked out, only `WakeUp` does anything.
2. `act` dispatches the command (`walk`, `interact`, `craft`, `build`…).
   Each checks its rules first; a refused command returns one event saying
   why (`Unable`, `CannotCraft`, `CannotBuild`…) and **costs no time**.
3. Work that succeeds calls `pass_time(seconds)`, which first makes the
   time longer if you're tired (D80: `body::slowdown_percent`), then simulates the
   world **one second at a time** (D29): air spreads and vents, heat moves,
   you breathe and keep warm, cells charge and drain, battery banks charge
   and drain with their networks, sleep pressure builds, ambient sounds roll.
   Waiting, sleeping and cranking call `pass_seconds` instead, which
   passes the time exactly: being tired doesn't make a wait longer.
   If you black out mid-way, the work is abandoned: nothing is used up or
   made.
4. Then the work's effect happens (a tile changes, an item is made), with
   an event for it.
5. After any command: machines that gained or lost power get `Powered`
   or `PoweredDown` events,
   newly carried kinds may teach crafts and constructions (`Inspired`,
   `InspiredToBuild`), and what you can see is worked out again.

Rules the menu and the screens show ("can I do this, and if not why?")
live in the sim, and the same function is checked again inside `apply`:
`interact::options_at` / `interact::blocked`, `World::craft_blocked`,
`World::build_blocked_at`. The reason is a `Blocked` value; the TUI turns
it into words (`text.rs`).

`world.rs` is long. New `World` code can go in a **child module** in
`src/world/`, declared with `mod name;` at the top of `world.rs`, like
`world/build.rs` (building), `world/grid.rs` (which machines have
power), `world/sleep.rs` (sleep pressure and sleeping) and
`world/haul.rs` (taking and putting down one item at a time) and
`world/status.rs` (your needs against your surroundings, for the `@`
screen), `world/unease.rs` (how the dark wears on your nerves) and
`world/wear.rs` (wear on what runs, and maintaining it). A child module may use its parent's private fields, so its `impl
World` block works as if it were in `world.rs`. `map_file/wiring.rs` is
the same idea for the map loader.

## The systems inside the world

| Module | System |
|---|---|
| `pos.rs` | 3D positions (`Pos { x, y, z }`, D8) and the eight directions |
| `map.rs`, `map/layout.rs` | The tile grid: each tile's structure number, material and physical properties (`Tile`), with air and heat per tile, and the layout kept between seconds (see below) |
| `air.rs`, `space.rs` | Gases per tile, evening out across each connected space each second, venting through breaches; `Survey` sums up each space |
| `heat.rs` | Heat per tile, moving with air and between neighbours, lost through the hull, and added by machines (`HEAT_PER_JOULE`). Heat on board plus heat lost equals the start plus heat added, and is tested so |
| `airlock.rs` | Breach interlocks and airlock cycling |
| `body.rs`, `suit.rs`, `world/sleep.rs`, `world/status.rs` | Breath and warmth meters; sealed suits fed from canisters; sleep pressure, tiredness and the slowdown it brings (D80); your body's 100 W of heat into the air (D83) and the `BodyStatus` report of each need; unease from the dark tiles in view, counted with the view in `sight.rs` (D88) |
| `power.rs` | Cells in joules, tools and lamps drawing watts, chargers |
| `wiring.rs`, `world/grid.rs` | The cable layer (kept on `Map`), networks found by flood fill, and each second's budget per network: supply against draw, batteries charged or drained, brown-outs by priority, and each powered machine's waste heat and scrubbing (D76–D79). Worked out when needed, never saved; only battery charge (on each furniture `Piece`) is state. Each second the grid runs, what's running wears (`world/wear.rs`, D89): conditions live on `Map` (a structure's and a cable's, per tile) and on each `Piece` |
| `fov.rs`, `light.rs`, `sight.rs` | What's lit, what you can see, and what you remember |
| `interact.rs` | The interact menu's rules and `Blocked` |
| `ingredients.rs` | Choosing which carried or nearby items a craft or recipe uses, or only those just like the player's pick for a row (D84) |
| `rng.rs` | Seeded random streams, one per system (D22); never `rand::rng()` or the clock |
| `hash.rs` | The stable hash behind `state_hash` |
| `save.rs` | World ⇄ save text, with `SAVE_VERSION` (D23) |
| `calendar.rs` | Seconds since the start → the ship's date and time |

Numbers are whole numbers in real units: seconds, millikelvin, joules,
watts, millilitres. There's no floating point in the sim, so every machine
plays exactly the same game.

### What's kept, and what's skipped (D90)

The world runs one second at a time, and a night's sleep is 28,800 of
them, so the per-second work is kept small. Three rules make it fast
without changing a single bit of the game:

- **The layout is kept.** Air and heat move along paths that depend only
  on what each tile *is*: the connected spaces, the links between tiles
  of air, the hull damage round each space, and the tiles facing the
  hull. `Map` keeps them in a `Layout` (`map/layout.rs`), worked out
  when first needed. **`Map::place` throws it away** (so does loading),
  and the world works it out again at the end of the command, and when
  a game is made or loaded (`World::refresh_kept`), so between commands
  it's always there. So anything that changes what a tile is must go
  through `Map::place`.
- **So is the wiring.** The networks the cable makes, and the working
  machines on them, are kept on `Map` as a `Wiring` (`wiring.rs`),
  worked out by the world (`World::refresh_wiring` in `world/grid.rs`)
  each second before the grid runs, before and after each command, and
  when a game is made or loaded.
  `Map::place`, `Map::set_cable` and loading throw it away, and so does
  `Map::set_condition` when something breaks or is mended (wearing a
  little every second doesn't). Furniture (charge, thermostats, the
  crank) is still read every second.
- **What's still is skipped.** A space with no hull damage whose air has
  settled, and that nothing has touched since, would split into exactly
  the same air again: `spread_air` skips it. A space where no heat moved
  last second (between its tiles or out through the hull), untouched
  since, would stay exactly as it is: `spread_heat` skips it. The `Map`
  methods that change air or heat (`set_air`, `convert_air`,
  `add_heat`, `set_temperature`) mark the space as touched; they're the
  only code that can, since the fields are private to `Map`.

None of this is saved (`#[serde(skip)]`), and two maps are equal
whatever they keep. The doc comment on `Map` ("What a map keeps") has
the full table of which method throws away or marks what, and the rule
for new code inside the map module. `scripts/bench.sh` measures the speed;
`tests/equivalence.rs` and `src/map/reference.rs` prove the game is the
same.

## The terminal front-end

| Module | What it does |
|---|---|
| `main.rs` | Finds `data/`, loads content and the start map, opens the save slot, runs the draw-and-read-a-key loop |
| `content.rs` | Finds the data folder (`$NIGHTHAWK_DATA`, `./data`, the build-time path) and reads each content folder, then the tile set and keys in `data/tui/` |
| `skin.rs`, `skin/` | The front-end's own data, which the sim never sees: the tile set (`data/tui/tiles.json`, `skin/tiles.rs`: each structure, furniture, item and cable's glyph and colour, and each material's colour, by content id) and the action keys (`data/tui/keys.json`, `skin/action_keys.rs`). Both are checked against the content at startup (every id has an entry, none is unknown, glyphs are one character, keys are unique and clash with no game key), and an `App` holds them as its `skin`, which drawing and key handling take |
| `saves.rs` | The save file on disk (`$NIGHTHAWK_SAVE_DIR`, or the platform's data folder) |
| `keys.rs` | Keys to actions: plain lookup tables (`KEYMAP`, `GAME_KEYS`, `INVENTORY_KEYS`) that also describe each key for the help; an action's key comes from the skin's `ActionKeys`, checked against these by `check_action_keys` |
| `app.rs` | `App`: which screen is open and what's highlighted (`inventory`, `crafting`, `building`, `wearing` are each an `Option<usize>`), the log, and what each action does. It sends `Command`s to the world |
| `ui.rs` | Drawing: the map with overlays, the sidebar, the log, and each screen that takes the map's place. A `View` struct carries what's open |
| `text.rs` | Every word the player reads: log lines for events, and the reasons for `Blocked` |
| `help.rs` | The `?` screen, built from the key tables and the content |
| `choose.rs` | Asking what a craft or construction is made from when there's a choice (D84, D85), in the crafting or build screen's place |
| `character.rs` | The character screen (`@`, D83): each need beside what's around you, worded from `World::body_status` |
| `haul.rs` | The move-items screen (`/`, D81): what's around you beside your pockets, drawn and moved a stack at a time |
| `title.rs`, `args.rs` | The title menu; `--seed` and other options |
| `editor.rs`, `editor/` | The level editor (`--edit`, `e` on the title menu): a third `Screen` that edits a `LoadedMap` with the sim's `map_file/edit.rs` operations, finds things (`editor/find.rs`), draws a whole deck (`editor/draw.rs`) and saves with `write_map` after checking the text loads back as the same map (`editor/file.rs`, its only file I/O). `T` play-tests the map in a game that's never saved |

The front-end decides nothing about the rules: if a screen needs to know
whether something is possible, it asks the world.

## Tests

- **Unit tests** sit at the bottom of each module (`#[cfg(test)] mod
  tests`), using `parse_map_for_tests` and the small test content (see
  AGENTS.md's Gotchas for what's in it).
- **Integration tests** in `crates/nighthawk-sim/tests/` load the real
  `data/` through `tests/common/mod.rs`. Some are worth knowing by name:
  - `determinism.rs`, the golden test: a scripted game must end in a
    stored state hash. Content is hashed, so any content change moves the
    hash; the seconds and ambient-sound count in its failure message say
    whether the *game* changed.
  - `reachable.rs`: everything craftable and buildable can be had on the
    ship from a fresh start.
  - `new_content.rs`: a new mechanic in JSON alone, and no Rust names it.
  - `content.rs`: the shipped data and map are sound.
  - `schemas.rs`: `data/schema/` matches the Rust types.
  - `equivalence.rs`: scripted games on the benchmark ship
    (`tests/bench_ship`, five decks built in code) and today's ship give
    the same events and state hashes as before the sim was made faster
    (D90), including things wearing out, breaking and being mended. The
    unit tests in `src/map/reference.rs` check the air and heat against a
    kept copy of the old, plain code every second, on a test ship and on
    forty random ones. For random whole games against any older commit,
    there's `agent-tools/compare.py`.
- **TUI tests** draw into a test backend (`draw_screen(80, 24, …)`) and
  check the text, including that everything fits 80×24.
- `scripts/check.sh` runs every gate: format, clippy (warnings are
  errors; `clippy.toml` caps functions at 60 lines and nesting at 4),
  tests, docs, coverage (at least 90%; the sim stays near 100%) and
  complexity (lizard, no function over 10).
