# Architecture

The code map: where things live, how a command flows, what to touch for new
content. Rules are in [CONTRIBUTING.md](CONTRIBUTING.md) and
[AGENTS.md](AGENTS.md); tools are in [TOOLING.md](TOOLING.md). `D<n>` points
into the [decision log](docs/scoping/03-decisions.md), which says *why*.

## Crates

```text
 data/*.json ─▶ nighthawk-tui ──text──▶ nighthawk-sim
                (files, keys, draw,     Content::load, parse_map, World::new(map, seed)
                 saves)                          │
 key ─▶ keys.rs ─▶ app.rs ── Command ──▶ World::apply
 screen ◀─ ui.rs ◀─ text.rs ◀── Vec<Event> ──────┘
```

- **`crates/nighthawk-sim`**: all rules and state, no I/O (D18). Front-ends
  pass in text (content, map, save) and a seed, send `Command`s, get `Event`s.
- **`crates/nighthawk-api`**: what every front-end shares (D98): finding and
  reading `data/` (`content.rs`), save files (`saves.rs`), every word for events
  and refusals (`text.rs`) and for what things are (`describe.rs`), the message
  log (`log.rs`). Also the working-out several screens share: choosing what to
  make something from (`making.rs`), moving things (`hauling.rs`), your needs
  (`needs.rs`), where to find ingredients (`ingredients.rs`). And **the API**: a
  `Scene` of what you can see and do (`scene.rs`), `Panel`s for your things,
  crafting, building and so on (`panel.rs`, `panel/`), the air, heat and wiring
  tile by tile (`overlay.rs`), and a `Session` that takes requests, refuses
  out-of-date ones and saves (`session.rs`). No glyphs, colours, keys or layout.
- **`crates/nighthawk-tui`**: ratatui front-end. Maps keys to commands and draws.
  It decides no rules: it asks the world.
- **`crates/nighthawk-server`**: the browser version (D99). Holds one `Session`
  and answers with it as JSON over HTTP; see [below](#the-browser-front-end).
- **`crates/nighthawk-ship`**: `nighthawk-ship` command line. Loads a map, save
  or ship database into in-memory SQLite (`export.rs`, `schema.sql`, `ship.rs`,
  `files.rs`, `cli.rs`) for SQL questions. An experiment; usage is in
  [TOOLING.md](TOOLING.md#asking-a-ship-questions-nighthawk-ship).

## Content is data (D43)

JSON in `data/`, one folder per kind. The sim knows what each *field* means,
never a particular thing: no Rust outside tests names an id like `"door"`
(`tests/new_content.rs` proves it). Content has no glyphs, colours or keys
(D94); those are the TUI's, in `data/tui/`.

| Folder | Module | Is |
|---|---|---|
| `qualities/` | `quality.rs` | Tool qualities (LASER, SCREW…) and levels |
| `actions/` | `action.rs` | Interact-menu verbs: reach, time, effect |
| `materials/` | `material.rs` | What things are made of: properties, tags, what works them |
| `structures/` | `structure.rs` | What a tile *is*, as physical properties |
| `furniture/` | `furniture.rs` | Things on the floor, maybe several tiles |
| `cables/` | `wiring.rs` | Cable kinds; whether each conducts (D76) |
| `items/` | `item.rs`, `power.rs`, `suit.rs` | Carried and worn things |
| `recipes/` | `recipe.rs` | Structure/furniture/cable becomes something else |
| `crafts/` | `craft.rs` | Items to items (`C` screen) |
| `constructions/` | `construction.rs` | What you build on a tile (`B` screen) |
| `wear/` | `wear.rs` | What wears out, how fast, what mends it (D89) |
| `maps/` | `map_file.rs`, `map_file/` | Ships: decks, items, furniture, wiring. `nighthawk` starts a game (D95); `aft_ring` and `shuttle` with `--ship` |

`content.rs` loads the folders in `CONTENT_FOLDERS` order (a kind may refer
only to earlier kinds) into one `Content`. Each module has a `Deserialize` type
with `deny_unknown_fields` and `JsonSchema` (D17, D48), a `parse_*` that checks
every reference and names folder, file and entry on error, a `hash_into`, and a
small `test_*()` set for `Content::for_tests()`. `World` keeps and saves its own
`Content`, so editing `data/` never changes a game in progress (D35). Tiles,
items and commands refer to content by **number** (its place in the list).

**To add a kind of content** touch only the sim: its module; `content.rs`
(`CONTENT_FOLDERS`, `Content`, `parse`, `hash_into`, `ContentError` with
`folder`/`Display`, `minimal()`, `for_tests`); `schema.rs`; `lib.rs` (`mod`,
`pub use`). The compiler flags missed destructurings. Then regenerate schemas
(`NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-sim --test schemas`) and
document it in `data/README.md`.

## `World::apply`, the only door

`world.rs` holds `World`: map, player, clock (`seconds`), RNG streams, meters,
content, floor items, furniture, worn gear, what you've seen and the item kinds
you've carried. All of it is saved (D23) and in `state_hash` (D22).

`World::apply(Command) -> Vec<Event>` is the only way the world changes and the
only place time passes (D7):

1. Blacked out: only `WakeUp` works.
2. `act` dispatches (`walk`, `interact`, `craft`, `build`…). Rules are checked
   first; a refusal is one event (`Unable`, `CannotCraft`…) and **costs no time**.
3. Success calls `pass_time(seconds)`: tiredness stretches it (D80), then the
   world runs **one second at a time** (D29): air, heat, breathing, cells,
   batteries, sleep pressure, ambient sounds. Waiting, sleeping and cranking use
   `pass_seconds` (exact, no stretch). Blacking out mid-way abandons the work.
4. The effect happens (tile changes, item made) with an event.
5. After any command: `Powered`/`PoweredDown` events, crafts and constructions
   taught by newly carried kinds (`Inspired`, `InspiredToBuild`), view redone.

"Can I do this, and why not?" lives in the sim and is re-checked inside `apply`:
`interact::options_at`/`blocked`, `World::craft_blocked`,
`World::build_blocked_at`. The reason is a `Blocked`; the TUI words it.

`world.rs` is long, so code goes in child modules in `src/world/` (they see the
parent's private fields): `build` (building), `grid` (power), `sleep`, `haul`
(one item at a time), `status` (needs vs surroundings), `unease` (the dark),
`wear` (wear and maintenance). `map_file/wiring.rs` does the same for the loader.

## Systems

Numbers are whole numbers in real units (seconds, millikelvin, joules, watts,
millilitres): no floats, so every machine plays the same game.

| Module | System |
|---|---|
| `pos.rs` | 3D `Pos { x, y, z }` (D8), eight directions |
| `map.rs`, `map/` | Tile grid with air and heat, plus kept layout and wiring (below); `map/solid.rs` the heat in each tile's walls and floor (D96) |
| `air.rs`, `space.rs`, `airlock.rs` | Gas spreading per connected space, venting, `Survey`, breach interlocks |
| `heat.rs` | Heat in air (moving with it, mixing each second) and in each tile's solid part, which soaks it up from the air, passes it along the deck and loses it to deep space once a minute (D96); added by machines; conservation is tested |
| `body.rs`, `suit.rs`, `world/sleep.rs`, `world/status.rs` | Breath, warmth, sealed suits, sleep and slowdown (D80), body heat (D83), `BodyStatus`, unease from dark tiles (D88, counted in `sight.rs`) |
| `power.rs` | Cells (joules), tools and lamps (watts), chargers |
| `wiring.rs`, `world/grid.rs`, `world/wear.rs` | Cable networks by flood fill; per-second budget: supply vs draw, batteries, brown-outs by priority, waste heat, scrubbing (D76–D79). Worked out, never saved; only battery charge (on each `Piece`) is state. Running things wear (D89): conditions live on `Map` and each `Piece` |
| `fov.rs`, `light.rs`, `sight.rs` | Light, view, memory |
| `interact.rs`, `ingredients.rs` | Menu rules and `Blocked`; which items a craft uses (D84) |
| `rng.rs`, `hash.rs` | Seeded streams (D22), the stable `state_hash` |
| `save.rs` | World ⇄ text, `SAVE_VERSION` (D23) |
| `calendar.rs` | Seconds to ship date and time |

### What a map keeps (D90)

A night's sleep is 28,800 seconds, so per-second work is trimmed without
changing the game:

- **Layout** (spaces, air links, hull damage) is kept in
  `map/layout.rs`. `Map::place` and loading discard it; `World::refresh_kept`
  rebuilds it after each command and on make/load.
- **Wiring** (networks, working machines) is kept as `Wiring`;
  `World::refresh_wiring` (`world/grid.rs`) rebuilds it. `Map::place`,
  `Map::set_cable`, loading and `Map::set_condition` (a break or mend) discard it.
- **Still air and heat are skipped.** `spread_air` and `spread_heat` skip a
  space that hasn't changed; `Map::set_air`, `convert_air`, `add_heat`,
  `set_temperature` and the minute's `conduct_heat` (D96) mark it touched
  (the fields are private). `conduct_heat` itself skips nothing.

None is saved (`#[serde(skip)]`; `map/kept.rs`). The doc comment on `Map`
("What a map keeps") has the full table and the rule for new code in the map
module. `scripts/bench.sh` times it; `tests/equivalence.rs` and
`src/map/reference.rs` prove the game is unchanged.

## The terminal front-end

| Module | Does |
|---|---|
| `main.rs`, `args.rs` | Load data and map, open save slot, draw-and-read-key loop; options |
| `content.rs` | Load the map with `nighthawk-api`, then `data/tui/` |
| `skin.rs`, `skin/` | TUI-only data the sim never sees: tile set (`data/tui/tiles.json`: glyph and colour per structure, furniture, item, cable, material id) and action keys (`keys.json`). Checked at startup (every id present, none unknown, one-char glyphs, unique keys that clash with no game key). `App` holds it as `skin` |
| `keys.rs` | Lookup tables (`KEYMAP`, `GAME_KEYS`, `INVENTORY_KEYS`) that also feed help |
| `app.rs` | `App`: open screen, highlights (`inventory`, `crafting`, `building`, `wearing`: each `Option<usize>`), log; sends `Command`s |
| `ui.rs` | Drawing: map, sidebar, log, screens; a `View` carries what's open |
| `help.rs` | The `?` screen (the other words are in `nighthawk-api`) |
| `choose.rs`, `character.rs`, `haul.rs`, `title.rs` | Ingredient choice (D84, D85), `@` screen (D83), move-items `/` (D81), title menu |
| `editor.rs`, `editor/` | Level editor (`--edit`, or `e` on the title): a third `Screen` editing a `LoadedMap` with the sim's `map_file/edit.rs`; `find.rs`, `draw.rs`, `palette.rs`; saves with `write_map` after checking it reloads identically (`file.rs`, its only file I/O). `T` play-tests, never saved |

A new `View` or `App` field must be added wherever one is built field by field;
use `..View::default()` in new tests.

## The browser front-end

| File in `crates/nighthawk-server/` | Does |
|---|---|
| `src/main.rs`, `args.rs` | Load everything, claim the saves, serve, save every few seconds and on stopping; options |
| `src/web.rs` | The addresses: `GET /api/scene`, `GET /api/look?x&y&z`, `POST /api/panel`, `GET /api/overlay/air` (`heat`, `power`), `POST /api/request`, the pages and pictures |
| `src/guard.rs` | Turns away requests from other websites |
| `src/pages.rs` | The pages, built in, and the guess at which one to send |
| `src/art.rs` | Loads and checks `data/web/tiles.json` and its SVGs |
| `page/api.js` | Fetches the scene, sends requests; never retries one by itself |
| `page/map.js` | The canvas map with mouse and touch, its overlays' colours, and the tiles a question marks |
| `page/panels.js` | HTML for meters, looks, any panel, choices, log, title |
| `page/desktop.*`, `phone.*` | Each layout: which panels go where, keys or direction pad |

The pages hold no rules. Each `Choice` has its words, the reason if it can't be
done, and what it `does`: `commands` to send back unread, or `opens`, the panel
to ask for next ("from which scrap?", "which way?"). One function in `panels.js`
draws every panel, so a new action, kind of content or panel needs no new
drawing code. Every answer carries the `revision` it was made from, and its
choices go back with it, so the second of two quick clicks is refused.

A new panel: a `Show` variant and a function in `panel/` that fills in a
`Panel`; then its name in the lists of buttons in `desktop.js` and `phone.js`.

## Tests

- **Unit tests** at the bottom of each module, using `parse_map_for_tests` and
  the small test content ([AGENTS.md](AGENTS.md#gotchas) lists it).
- **Integration tests** in `crates/nighthawk-sim/tests/` load the real `data/`
  via `tests/common/mod.rs`: `determinism.rs` (golden state hash),
  `reachable.rs` (everything craftable is obtainable), `new_content.rs`,
  `content.rs` (shipped data sound), `schemas.rs`, `write_map.rs` (maps are in
  `write_map` form), `equivalence.rs` (kept state matches fresh working-out,
  on `tests/bench_ship` and the shipped ships). `agent-tools/compare.py`
  compares random games against an older commit.
- **TUI tests** draw into a test backend (`draw_screen(80, 24, …)`) and check
  the text, including that it fits 80×24.
- Gates and limits: [TOOLING.md](TOOLING.md#all-checks-at-once).
