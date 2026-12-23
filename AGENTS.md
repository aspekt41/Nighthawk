# AGENTS.md

Rules for AI agents. Condenses [CONTRIBUTING.md](CONTRIBUTING.md) and
[TOOLING.md](TOOLING.md) (for people) plus agent-specific notes.

## Project

Turn-based terminal survival/base-building game in Rust: reclaim a dead
starship one sealed room at a time. Crates: `crates/nighthawk-sim` (pure
rules, no I/O), `crates/nighthawk-api` (words, saves, data loading and the API
every front-end shares), `crates/nighthawk-server` (the browser version),
`crates/nighthawk-tui` (ratatui front-end, level editor),
`crates/nighthawk-ship` (ship database CLI). Content: JSON in `data/`.
Decisions and design history: `docs/`.

## Before you change anything

1. Read [`docs/scoping/03-decisions.md`](docs/scoping/03-decisions.md). Don't
   contradict a decision; if the task needs another choice, stop, ask the
   owner, then record it there.
2. Find the current step in
   [`docs/scoping/02-scope-and-roadmap.md`](docs/scoping/02-scope-and-roadmap.md)
   (M0–M7 table, done steps ✅); the newest `D<n>` rows say what the last
   step did and what's planned; the milestone's handoff file (like
   [`04-m3-handoff.md`](docs/scoping/04-m3-handoff.md), read first when
   starting M3) has the next decision number and save version. M4.3 (faster
   sim) is done: [`05-m4.3-plan.md`](docs/scoping/05-m4.3-plan.md).
3. Install the gate tools, or `scripts/check.sh` *skips* coverage and
   complexity yet says "All checks passed": `pip install lizard`,
   `rustup component add llvm-tools-preview`,
   `cargo install cargo-llvm-cov --locked`. Then `git status` and
   `CI=1 scripts/check.sh` (a missing tool then fails) for a known-good start.
4. Read [ARCHITECTURE.md](ARCHITECTURE.md): code layout, how a command flows
   through `World::apply`, what to touch for a new kind of content.

## Commands

From the repository root; toolchain pinned in `rust-toolchain.toml`.

```sh
scripts/check.sh                                  # ALL gates: fmt, clippy, tests, docs, coverage, complexity
scripts/bench.sh                                  # how fast the sim is: 8 hours on three ships (D90)
cargo run -p nighthawk-tui                        # run the game (needs a real terminal; see below)
cargo run -p nighthawk-tui -- --ship aft_ring     # new games on the small test ring (default: the Nighthawk, D95)
cargo run -p nighthawk-server -- --seed 42 --port 8123   # the browser version (set NIGHTHAWK_SAVE_DIR)
cargo test --workspace                            # all tests (run from root, not a crate dir)
cargo test -p nighthawk-sim <name_fragment>       # a subset of tests
cargo fmt --all                                   # format
cargo clippy --workspace --all-targets -- -D warnings
cargo llvm-cov --workspace --show-missing-lines   # which lines no test reaches
lizard -l rust -C 10 -w crates/                   # functions over cyclomatic complexity 10
```

## Architecture rules (do not break)

1. **The sim is pure:** no terminal, file I/O or clock in `nighthawk-sim`.
   Front-ends pass text in: `Content::load(read_folder)` asks for each folder
   in `CONTENT_FOLDERS` as a list of `ContentFile { name, text }` and checks
   it all; then `parse_map(&str, &content)`; `World::new(map, seed)`.
   - A new kind of content goes only in `crates/nighthawk-sim/src/content.rs`
     and its own module; no front-end or test-helper changes (D43). Its file
     shape derives `JsonSchema` with a schema in `src/schema.rs`. After
     changing any content type, regenerate `data/schema/`:
     `NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-sim --test schemas`.
   - No Rust code may know a content id (`"door"`, `"weld"`…);
     `tests/new_content.rs` enforces this for riveting only.
   - `World` may split into child modules in `src/world/` (D75), which see
     its private fields.
2. **Deterministic (D22).** Randomness only via `GameRng`
   (`crates/nighthawk-sim/src/rng.rs`): one new `Stream` variant with a new
   number per new system; never renumber or reuse; never `rand`'s helpers,
   `rand::rng()` or the clock. New state → `World::state_hash`; new
   content-type field → its `hash_into`. Hashed fixed lists (`Effect`,
   `Vertical`): append entries, each with a never-reused `hash_id`.
3. **Saves (D23).** `World` state is saved automatically. A new field in
   `Content` or `World` changes the save: bump `SAVE_VERSION`
   (`crates/nighthawk-sim/src/save.rs`); decide whether older versions load
   (`#[serde(default)]` on the field, accept them in `check_header`); update
   the version and save-format tests; `agent-tools/bless.py` the
   `EXPECTED_SAVE` snapshot.
4. **`World::apply(Command) -> Vec<Event>` is the only way the world
   changes** and the only place `seconds` advances. Actions cost seconds
   (`STEP_SECONDS`, `CLIMB_SECONDS`… in `world.rs`; D29), simulated one
   second at a time; failed actions (bumping a wall) cost none. No real-time
   ticking (D7).
5. **Positions are 3D** `Pos { x, y, z }` (D8).
6. **Strict JSON content:** `#[serde(deny_unknown_fields)]`, validated on
   load, errors name the exact location (D17).
7. **Default keys are plain keys**, no kitty keyboard protocol (D16).
8. **No `unsafe`** (workspace lints forbid it). **Single-player only** (D3).

## How to work

- **Small steps:** only the roadmap step asked for.
- **Tests with the code:** normal case, edge cases, every error path; names
  are behaviour sentences. Keep the sim crate at 100% line coverage.
- **Gates are fixed:** never raise thresholds in `clippy.toml` or
  `scripts/check.sh`, add `#[allow(...)]`, or delete, skip or weaken a test.
  Split functions, flatten nesting, use tables for long `match`es. Gate
  wrong? Ask the owner.
- **Comments for a Rust learner:** explain *why* in plain English, and each
  idiom the first time it appears.
- **Dependencies:** maintained crates, exact versions (`cargo add
  name@x.y.z`). Use `ratatui::crossterm`, never a separate crossterm.
- **Verify:** after changing behaviour, run the game (below) and report
  what the screen really shows, failures included.
- **Copy an existing feature end to end**, grepping one name through.
  Construction followed crafting: `craft.rs` (content) →
  `World::craft_blocked`, `World::craft` → `Command::Craft`,
  `Event::Crafted`/`CannotCraft` → `keys.rs` (`GAME_KEYS`,
  `crafting_action`) → `app.rs` (`crafting: Option<usize>`, `on_crafting`)
  → `ui.rs` (`crafting_panel`) → `text.rs` in
  `nighthawk-api` (log lines) → `help.rs`
  (`HelpContext`).

## Agent tools

Use by default; details in
[`agent-tools/tool-descriptions.md`](agent-tools/tool-descriptions.md).

- `agent-tools/show.py FILE PATTERN`: read before editing; runs `cargo fmt`
  first, so you see what an edit must match.
- `agent-tools/replace.py FILE`: edit via OLD/NEW blocks on stdin, not
  ad-hoc Python or `sed`. Formats; ignores whitespace and rustfmt's
  trailing commas; refuses an OLD matching nowhere or twice (shows the
  closest text); all edits or none. `--all` for
  renames; a `...` line in OLD spans everything between its neighbours.
- `agent-tools/play.py KEYS`: run the game (below), not hand-written tmux.
- `agent-tools/compare.py`: random games (both ships, wear, save/load) on
  an older commit vs the working tree, checking every command's events,
  state hash and save match. Run after any speed-up, refactor or tidy-up
  (`--base HEAD`: uncommitted changes only).
- `agent-tools/bless.py TEST FILE CONST`: a snapshot (like `EXPECTED_SAVE`
  in `save.rs`) changes on purpose: writes the failing test's actual value
  into the constant. Read the diff before committing.
- New tool for a recurring mistake: tests in `agent-tools/test_tools.py`,
  section in `tool-descriptions.md`.

## The golden determinism test

`crates/nighthawk-sim/tests/determinism.rs` checks a scripted game's
`state_hash`. CI (`.github/workflows/ci.yml`) runs `scripts/check.sh` on
Linux and tests on Linux and macOS, this one also in release mode.

- Fails when gameplay shouldn't change: you added a bug or non-determinism;
  fix it. Never loosen the test.
- Gameplay should change (new rule, roll, map or content): take
  `EXPECTED_STATE_HASH` and `EXPECTED_AMBIENT_COUNT` from the failure message
  and say why in the commit. Unchanged seconds (1866) and ambient count (74)
  mean only content changed; if either moved, find out why first.

## The sim

- **`Map` keeps what rarely changes (D90):** layout (spaces, links, hull),
  wiring (networks, machines); skips still air and heat. Outside
  `map.rs`/`map/` use `Map::place`, `Map::set_cable`, `Map::set_condition`
  and the air/heat methods (fields are private). Inside, code writing those
  fields must give the notice (`tiles_changed`, `air_changed`,
  `heat_changed`, `wiring_changed`) per "What a map keeps" on `Map`;
  `tests/equivalence.rs` checks after every command. A unit test changing a
  world's *content* (a bulb's watts) must call `world.map.forget_kept()`.
- **Per-second code:** `scripts/bench.sh` before and after (time must not
  grow; its two state hashes must not change), then `agent-tools/compare.py`.
  If it or `tests/equivalence.rs` fails, the game changed: find out why.
- **Power needs cable (D77):** a machine (`supplies_w`/`draws_w`) connects
  only via cable on its tile; no `wiring` rows means a dark bulb.
- **Sleep tests (D80, D88):** sleepers wake at any warning; small sealed
  rooms get cold and low on oxygen within hours. Use a hot room (100 °C, or
  `heat::MAX_CELSIUS` and a bigger room for sixteen hours), lit end to end
  from both sides (dark tiles in view wake by unease; wall lamps shadow
  their own wall). Set `world.sleep_pressure`/`world.unease` directly.
- **Expected extra events:** test content using `scrap` teaches
  constructions, so tests picking up scrap and comparing every event see
  `InspiredToBuild`; update them and say why.
- **Ships (D91, D95):** `data/maps/nighthawk.json`, five 64 × 32 decks,
  is what new games start on (`tests/nighthawk.rs` plays its opening);
  `data/maps/aft_ring.json`, a small two-deck ring (`--ship aft_ring`), is
  the test fixture: `common::start_world` and most scripted sim tests, and
  TUI tests via `load_start_map(Some("aft_ring"))`; `shuttle.json` is a demo
  of a ship that isn't a box. Content tests (`tests/content.rs`,
  `tests/reachable.rs`) cover every shipped map, so new content need only be
  on *some* ship (or made).
- **Descriptions are one short sentence** (D102; `tests/content.rs`), at
  most 130 characters, naming a material only if it never varies.
- **New furniture** needs a smash and a dismantle recipe; a dismantling tool
  other than SCREW goes in `dismantling_tool` in `tests/content.rs`.
- **Shipped maps are ids only (D94):** deck `tiles` rows are runs like
  `["bulkhead", 3]`, `cable` rows too (`null` = none), `furniture`/`items`
  lists by top-left `[column, row]`. They must equal `write_map`'s output
  (`tests/write_map.rs`): use the level editor (`--edit` on a copy) or,
  after a hand edit, save the output of
  `cargo run -q -p nighthawk-ship -- rewrite FILE`. Test maps in code use a
  character `legend` and `rows` (a top-level `start` means ids).
- **Edit JSON data as text** by exact string replacement; Python's `json`
  round-trip reformats the whole file.

## The TUI

- **Looks and keys are the TUI's (D94):** `data/tui/tiles.json`,
  `data/tui/keys.json` (`crates/nighthawk-tui/src/skin.rs`, `skin/`), by
  content id. A new structure, furniture, item, cable or material needs a
  tile, a new action a key, or the game won't start (error names the id).
  Draw via `Skin` (`App::skin`) or its `TileSet` by id
  (`tiles.structure(&s.id).glyph`); tests use `Skin::shipped()`; unknown
  test content draws as `?`.
- **A new `View` or `App` field** goes in every test building one field by
  field (the compiler lists them); new tests use `..View::default()`.
- **The sidebar is full:** hint lines ≤ 22 characters (`SIDEBAR_WIDTH` 24
  minus border), line count is what fits 80×24; tests fail if either grows.
  Repack hints, don't add lines.
- **Look and interact panels** hold 16 lines each at 80×24. Cable under a
  door adds a menu line, so shipped wiring runs around doors and the gear
  locker.
- **Level editor** (`crates/nighthawk-tui/src/editor.rs`, `editor/`):
  edits a `LoadedMap` with `map_file/edit.rs`, saves with `write_map`
  (`map_file/write.rs`) after `parse_map` confirms it loads back the same.
  `Screen::Editing`, `keys::EDITOR_KEYS`, `HelpContext::Editing` (no
  `World`, so `help::key_lines`/`render_help` take `Option<&World>`). `T`
  play-tests in `App::play_test` on a never-saved game.

## The browser version (D98, D99)

- **The API says what, never how it looks:** `nighthawk-api`'s `Scene` holds
  ids, words, readings, and `Choice`s that carry their `commands`, the next
  `Panel` to open, or the reason why not (D100). A new screen is a `Show`
  variant in `panel.rs`, never page logic. Logic a TUI screen shares goes in
  `nighthawk-api` (`making.rs`, `hauling.rs`, `needs.rs`…). No key names in shared words (`key_hint` in the TUI's `app.rs` adds
  them), no rules in JavaScript, nothing your character can't see or remember.
- **A new structure, furniture, item, cable or material** also needs an entry in
  `data/web/tiles.json` (an existing picture of the same size in tiles will
  do), or tests fail. How to draw one: `data/README.md`, "The browser game's
  pictures" (D101).
- **Pages** are in `crates/nighthawk-server/page/`, embedded by `pages.rs`
  (list a new file there): plain modules, no build step or CDN. Show text with
  `textContent`/`append`, never `innerHTML`. Change both layouts.
- **Look at it** after changing it: run the server with scratch saves and drive
  it with Playwright, at desktop size and as a phone (`devices['iPhone 14']`);
  the server is only stopped by its own process id, never by name.
- Commands arrive from outside: `World::apply` must never panic, whatever it's
  sent (`no_command_however_wild_can_stop_the_game` in `session.rs`); nor may
  `panel()` (`no_panel_however_wild_can_stop_the_game`).

## Running the TUI headlessly (tmux)

`agent-tools/play.py` builds, plays keys in a private tmux session with a
scratch save folder, prints the screen (or `--grep` lines) and cleans up:

```sh
agent-tools/play.py 'lelg{h*3}ehhx' --grep 'cut through|Pos'
agent-tools/play.py '{k*5}{l*23}>' '{show}' jjj --twice
```

- Named keys in braces (`{Enter}`, `{Esc}`). The debug build runs about
  300–600 game seconds per real second: `{wait:5000}` after a 20-minute job.
- Deep in the game: copy `data/` to scratch, put what you need on the map's
  `@` tile, pass `--data` that folder.
- Editor: `agent-tools/play.py --edit /scratch/copy.json` on a copied map;
  `S` saves over the opened file, so never point it at `data/`.

Manual recipe (what `play.py` does). Private socket only; never touch the
owner's sessions or run `tmux kill-server`:

```sh
cargo build -p nighthawk-tui
tmux -L nhtest new-session -d -s nh -x 100 -y 30 \
  "NIGHTHAWK_SAVE_DIR=/tmp/nh-saves ./target/debug/nighthawk-tui --seed 42"
sleep 1
tmux -L nhtest send-keys -t nh l l k .   # keys: right, right, up, wait
tmux -L nhtest capture-pane -t nh -p     # read the screen
tmux -L nhtest send-keys -t nh Q q       # leave without saving, then quit from the menu
```

- **Always set `NIGHTHAWK_SAVE_DIR` to scratch**, or quitting saves over the
  owner's game. Tests use `tempfile::tempdir()` with `SaveSlot::in_dir`.
- `--seed` skips the title menu (else `n` = new game) and makes the screen
  reproducible (same seed and keys, byte-identical `capture-pane`). `q` in a
  game saves and returns to the menu; `q` there exits.
- `NIGHTHAWK_DATA=/some/dir ./target/debug/nighthawk-tui` with a bad folder
  prints a precise error and exits 1 before raw mode.

## Gotchas

- **Raw strings and `#`:** `r#"..."#` ends at the first `"#`, `r##"..."##`
  at the first `"##`, and a map row like `"#######"` holds both. Build test
  map JSON with `format!` from a `[&str]` of rows (`test_world()` in
  `crates/nighthawk-sim/src/world.rs` and `crates/nighthawk-tui/src/ui.rs`).
- **Lizard reads `'` in a raw string as a char literal** and misjudges the
  function's length or complexity. Keep `'` out of raw strings.
- **Dispatch `match`es are near CCN 10** (`World::act`, `text::describe`,
  `text::describe_in`): new commands or events go in a helper
  (`handle_gear`, `build_text`, …), not a new arm.
- **Clippy's 60-line limit covers tests:** put long error-case lists in a
  checking helper (`construction::tests::check_errors`).
- **`cargo test` in a crate folder** tests only that crate; run from root.
- **Rust 2024:** clippy wants let-chains (`if let A = x && let B = y { }`),
  not nested `if let`. `std::env::set_var` is `unsafe`: tests pass paths or
  values as parameters instead (`find_data_dir` in
  `crates/nighthawk-api/src/content.rs`).
- **Map rows by script:** exact string replacement only; in `sed`/regex `.`
  matches anything and is also the floor glyph.
- **`set -e` ignores a failure left of `&&`:** each gate in
  `scripts/check.sh` goes on its own line.
- **Data folder:** `$NIGHTHAWK_DATA`, then `./data`, then the build-time repo
  path.

### Sim test maps and content

Sim unit tests import `crate::map_file::parse_map_for_tests as parse_map`,
which uses `Content::for_tests()` and puts the player on `floor` unless the
legend says what `@` is:

- **Qualities:** `LASER`, `WELD`, `SCREW`.
- **Actions** in order (numbers `OPEN`, `CLOSE`, `CUT`… `DISMANTLE`,
  `CRANK`, `MAINTAIN` in `crate::action::tests`): open, close, cut, repair,
  pick up, weld, take out, smash, dismantle, crank (60 s, D78), maintain
  (D89).
- **Materials:** steel, hard alloy; both tagged `metal`.
- **Structures:** one per tile kind, named for it (`wall`, `floor`, `door`,
  `open_door`…), plus `frame` (floor), `lamp` (wall, light 20), `airlock`
  (door, breach interlock of 2 tiles), `airlock_open`, `generator` (100 W to
  the cable under it), `dead_generator`, `bulb` (light 20, draws 10 W, dark
  unpowered), `space` (deep space, `outside`, around a ship that isn't a box).
- **Cables (D76):** `cable` `=`, `burnt` `%` (conducts nothing), `switch_on`
  `/`, `switch_off` `|`; laid with a `wiring_legend` and each deck's `wiring`
  rows.
- **Items** in order: `suit` (on `body`, two 1 L pockets); `cutter` (LASER
  1); `scrap`; `lamp` (light 2, no cell); `cell` (10 kJ); `torch` (light 3,
  draws 10 W) and `saw` (LASER 2, draws 100 W), both taking the cell;
  `boots` (on `feet`, 1.5 L, 100 ml pocket); `hood` (on `head`, sealed suit, 10 ml a second);
  `canister` (1 L oxygen, for the hood).
- **Furniture:** `crate` (in the way); `bench` (2 tiles wide, crafts in
  reach twice as fast, `crafting_speed_percent` 200); `stool` (walkable bed,
  D80); `cabinet` (blocks sight, holds 1 L); `dock` (holds 1 L, charges cells
  in it at 100 W, refills canisters at 100 ml a second); `pod` (2 tiles wide,
  revives you); `battery` (1 kJ at up to 50 W); `crank` (20 W while worked,
  D78); `heater` (50 W at priority 4, 25 °C thermostat, D79); `scrubber`
  (30 W at priority 7, scrubs 4 Pa CO₂ a second, D79).
- **Recipes** (action: target [needs] → result, time):
  - cut: `door` or `wall` → `floor`, 60 s
  - repair: `hull_crack` [2 metal scrap] → `wall` of the scrap's material,
    30 s; `frame` [1 scrap] → `door`, 20 s; `dead_generator` [1 scrap] →
    `generator`, 10 s; cable `burnt` [1 scrap] → `cable`, 30 s
  - weld [WELD 2]: `hull_crack` or `airlock` → `wall`, 40 s
  - smash: `crate` → 0–2 scrap; `cabinet` → nothing
  - dismantle [SCREW 1]: `crate` → 3 steel + 1 hard-alloy scrap; cable
    `cable` → removed, 1 scrap, 10 s
  - open/close: `door` ↔ `open_door`, 2 s; `airlock` ↔ `airlock_open`, 2 s
    each; cable `switch_on` ↔ `switch_off`, 1 s
- **Crafts:** 0 = `cutter` from 2 metal scrap (scrap's material), 60 s;
  1 = 2 `lamp`s from 1 scrap + a cutter with LASER 1, 30 s.
- **Constructions:** 0 = `wall` on `floor` from 2 metal scrap (scrap's
  material), SCREW 1, 60 s; 1 = `cabinet` from 1 scrap, 30 s; 2 = `bench`
  from nothing (always known), 10 s; 3 = `cable` through `floor` or `wall`
  from 1 scrap, 5 s.
- **Wear (D89):** `bulb` (SCREW 1, repaired with 1 scrap), `heater` (no
  tools), `cable` (SCREW 1, 1 scrap) wear while running; the generator never.
  Outside the sim (TUI, integration tests), set a condition by editing a
  save's text (`tests/wear.rs`).
- **Light:** test rooms are dark (only adjacent tiles seen) unless a wall has
  `*` with `"*": "lamp"` in the legend.
- **Heat and air:** waste heat and breathing change them; `Map::heat_added`
  and `Map::converted` balance the conservation tests. Your body adds 100 W
  to your tile's air each second (D83, `body::BODY_HEAT_W`), so small rooms
  warm as you wait. Walls and floors hold heat too (D96, `map/solid.rs`),
  moving once a game minute: `Map::set_temperature` sets only the air, which
  then follows its tile's solid part (`set_solid_temperature` sets that);
  `Map::filled` maps have no solid parts until `set_solid_capacities`.
- **Integration tests** share `crates/nighthawk-sim/tests/common/mod.rs`
  (loads the real `data/`). Every test file must call `common::start_world`
  so no helper is unused; never silence that with `#[allow]`.

## Keeping docs in sync

In the same commit as the code:

- Finished a roadmap step: tick it in `docs/scoping/02-scope-and-roadmap.md`
  (M0 row).
- Made a design, tech or process choice: add a `D<n>` row to
  `docs/scoping/03-decisions.md`.
- Changed how to run, play or check: `README.md`, `TOOLING.md`, and this
  file if agents are affected.
- Changed a content format: `data/README.md`.

The repository's markdown is the only copy of the docs (D95): there's no
outside copy to mirror.

## Commits

- One commit per step: code, tests, docs. Imperative summary under ~72
  characters, then a body saying what changed and why.
- Only to the branch you were told to use. Never force-push or commit
  `target/`.
- `scripts/check.sh` must pass with no skipped steps before you commit, and
  before reporting a step done you've seen the game run.
