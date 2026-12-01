# AGENTS.md

Instructions for AI coding agents working on Nighthawk. People should read
[CONTRIBUTING.md](CONTRIBUTING.md) and [TOOLING.md](TOOLING.md). This file
condenses both and adds what an agent specifically needs.

## Project in one paragraph

Nighthawk is a turn-based terminal survival and base-building game in Rust: you
reclaim a dead starship one sealed room at a time. It's a Cargo workspace with
two crates. `crates/nighthawk-sim` holds the pure game rules (no I/O).
`crates/nighthawk-tui` is the terminal front-end, built on ratatui. Content is
JSON in `data/`. Design history and every decision are in `docs/`.

## Before you change anything

1. Read [`docs/scoping/03-decisions.md`](docs/scoping/03-decisions.md). Don't
   contradict a decision. If the task needs a different choice, stop and ask
   the owner, then record the new decision there.
2. Find the current milestone step in
   [`docs/scoping/02-scope-and-roadmap.md`](docs/scoping/02-scope-and-roadmap.md)
   (the M0–M6 table). Starting M3? Read
   [`docs/scoping/04-m3-handoff.md`](docs/scoping/04-m3-handoff.md) first:
   where M2 left the game, a proposed plan and the questions to ask the
   owner before the first step. M4.3 (a faster sim) is done: its
   target, baseline, each step's speed-up and the result are in
   [`docs/scoping/05-m4.3-plan.md`](docs/scoping/05-m4.3-plan.md).
3. Run `git status` and `scripts/check.sh` so you start from a known-good state.
4. Read [ARCHITECTURE.md](ARCHITECTURE.md): where the code lives, how a
   command flows through `World::apply`, and what to touch to add a new
   kind of content.

## Starting in a fresh session

What an agent with no memory of this project had to work out again (the
M3.1 session, D75). Read this before your first edit.

- **Install the gate tools first.** A fresh container may lack them, and
  `scripts/check.sh` then *skips* coverage and complexity and still says
  "All checks passed". Install them, then run with `CI=1` so a missing
  tool fails instead:
  `pip install lizard`, `rustup component add llvm-tools-preview`,
  `cargo install cargo-llvm-cov --locked`, then `CI=1 scripts/check.sh`.
- **Where you are.** The roadmap's milestone row lists the steps with ✅;
  the newest `D<n>` rows of the decision log say what the last step
  did and what's planned. The handoff file for the milestone (like
  `04-m3-handoff.md`) has the next decision number and save version.
- **Follow an existing feature end to end** before building a similar
  one. Construction was modelled on crafting: `craft.rs` (content) →
  `World::craft_blocked` and `World::craft` (rules and effect) →
  `Command::Craft` and `Event::Crafted`/`CannotCraft` → `keys.rs`
  (`GAME_KEYS`, `crafting_action`) → `app.rs` (`crafting: Option<usize>`,
  `on_crafting`) → `ui.rs` (`crafting_panel`) → `text.rs` (log lines) →
  `help.rs` (`HelpContext`). Grep for one name and follow it through.
- **A new field on the TUI's `View` or `App`** must be added in every test
  that builds one field by field (`View { … crafting: None, … }`): the
  compiler lists them. Prefer `..View::default()` in new tests.
- **The sidebar is full.** Each key-hint line is at most 22 characters
  (`SIDEBAR_WIDTH` 24 minus the border), and the line count is what fits
  80×24; tests fail if either grows. Repack the hints rather than adding
  a line.
- **Complexity limits bite on dispatch `match`es.** `World::act`,
  `text::describe` and `text::describe_in` sit near CCN 10; a new command
  or event goes in a helper (`handle_gear`, `build_text`, …) rather than
  another arm.
- **Clippy's 60-line limit applies to tests too.** Long tables of error
  cases go in a helper that checks a list (see
  `construction::tests::check_errors`).
- **Content changes move the golden hash.** Read the failure message: the
  same seconds (1866) and ambient count (74) mean the scripted game played
  the same, so only content changed; take the new hash. A change in either
  number means the game changed: find out why first.
- **A new field in `Content` or `World` changes the save.** Bump
  `SAVE_VERSION`, decide whether older versions still load (give the new
  field `#[serde(default)]` and accept them in `check_header`), update the
  version tests, then `agent-tools/bless.py` the `EXPECTED_SAVE` snapshot.
- **New content can change existing tests' events.** Test content that
  uses `scrap` teaches constructions, so tests that pick up scrap and
  compare every event see an extra `InspiredToBuild`. That's expected;
  update the test and say why.
- **Power needs cable (D77).** A machine (`supplies_w` or `draws_w`) is
  connected only through the cable run through its tile: a test map with
  a generator and a bulb and no `wiring` rows leaves the bulb dark. Map
  changes can also crowd the look and interact panels (16 lines each at
  80×24): cable under a door adds a menu line, so the shipped wiring runs
  around doors and the gear locker.
- **Long sleeps need a room that stays livable (D80).** A sleeper
  wakes at any warning, and a small sealed test room grows cold and short
  of oxygen within hours (you breathe out CO₂, the hull leaks heat). Sleep
  tests use a hot room (100 °C, or `heat::MAX_CELSIUS` and a bigger room
  for sixteen hours) so nothing but the rule under test wakes them. Set
  `world.sleep_pressure` directly in unit tests rather than waiting.
  Dark tiles in view wake a sleeper too, by unease (D88): a sleep test
  room must be lit end to end, and wall lamps leave a shadow along their
  own wall, so light it from both sides. Set `world.unease` directly.
- **Content has no looks or keys (D94).** Glyphs, colours and action
  keys are the TUI's, in `data/tui/tiles.json` and `data/tui/keys.json`
  (`crates/nighthawk-tui/src/skin.rs` and `skin/`), keyed by content id;
  the sim never sees them. A new structure, piece of furniture, item,
  cable or material needs a tile there, and a new action a key, or the
  game won't start (the error names the id). Code that draws takes the
  `Skin` (`App::skin`) or its `TileSet`, and looks things up by id
  (`tiles.structure(&s.id).glyph`); tests use `Skin::shipped()`. Test
  content made in a TUI test that isn't in the shipped tile set draws
  as `?`.
- **Edit JSON data as text.** Loading a data file and writing it back with
  Python's `json` module reformats the whole file (every short array
  spread over lines). Insert the new entry with an exact string
  replacement instead.
- **`agent-tools/play.py` names keys in braces** (`{Enter}`, `{Esc}`), and
  long actions need time: the debug build simulates about 300 to 600 game
  seconds per real second, so add `{wait:5000}` after a 20-minute job or
  the screen hasn't caught up. To test something deep in the game, copy
  `data/` to your scratch folder, place what you need on the map's `@`
  tile, and pass `--data` that folder.
- **The sim keeps what rarely changes (D90).** `Map` keeps the layout
  (spaces, links, hull) and the wiring (networks, machines), and skips
  air and heat that are still. Outside `map.rs` and `map/` you can't get
  this wrong: the fields are private, so you change tiles with
  `Map::place`, cable with `Map::set_cable`, wear with
  `Map::set_condition` and air and heat with their `Map` methods, and
  each keeps what's kept right. *Inside* the map module, new code that
  writes those fields must give the matching notice (`tiles_changed`,
  `air_changed`, `heat_changed`, `wiring_changed`): the table under
  "What a map keeps" on `Map` says which. `tests/equivalence.rs` checks
  after every command that what's kept matches a fresh working-out. A
  unit test that changes a world's *content* after making it (a bulb's
  watts, say) must call `world.map.forget_kept()`: content never changes
  in a game, so nothing else notices.
  After touching per-second code,
  run `scripts/bench.sh` before and after: the time should not grow,
  and the two state hashes it prints must not change. Then run
  `agent-tools/compare.py`. If it or `tests/equivalence.rs` fails, the
  game changed: find out why.
- **Two ships (D91).** `data/maps/aft_ring.json` is the starting ship:
  `common::start_world` and most scripted tests play on it, and it's the
  default new game. `data/maps/nighthawk.json` is the big ship (five decks
  of 64 × 32), started with `--ship nighthawk` (the TUI and `play.py`);
  `tests/nighthawk.rs` plays its opening. The content tests in
  `tests/content.rs` and `tests/reachable.rs` run over every shipped map,
  so new content only has to be on *some* ship (or made). New furniture
  needs a smash and a dismantle recipe, and its dismantling tool goes in
  `dismantling_tool` in `tests/content.rs` if it isn't SCREW. Shipped maps
  are written in ids alone (D94): each deck's `tiles` rows are runs like
  `["bulkhead", 3]`, its `cable` rows the same with `null` for none, and
  its `furniture` and `items` are lists by top-left `[column, row]`; no
  characters at all. They must be exactly what `write_map` writes
  (`tests/write_map.rs` checks), so change them with the level editor
  (`--edit` on a copy) or, after a hand edit, run
  `cargo run -q -p nighthawk-ship -- rewrite FILE` and save its output.
  Test maps in code are still drawn with a character `legend` and `rows`
  (the loader reads both: a map with a top-level `start` is in ids).
- **The level editor** (`crates/nighthawk-tui/src/editor.rs` and
  `editor/`) edits a `LoadedMap` with the sim's edit operations
  (`map_file/edit.rs`) and saves with `write_map` (`map_file/write.rs`),
  checking with `parse_map` that the text loads back as the same map
  before writing. It's a third `Screen` (`Screen::Editing`), with its own
  keys (`keys::EDITOR_KEYS`) and help (`HelpContext::Editing`, which has
  no `World`, so `help::key_lines` and `render_help` take
  `Option<&World>`). `T` play-tests: the editor waits in `App::play_test`
  while a game runs on its map, which is never saved. To check it in
  tmux, copy a map to your scratch folder and pass
  `agent-tools/play.py --edit /scratch/copy.json`: `S` saves over the file
  it opened, so never point it at `data/`.
- **The Claude Docs copy** (*Nighthawk — Research & Scoping*) has a tab per
  scoping file. To add a decision, read the Decisions tab's table, then
  insert a row after the last one; to change the roadmap, replace the
  exact text in its cell.

## Commands

All from the repository root. The toolchain is pinned in `rust-toolchain.toml`.

```sh
scripts/check.sh                                  # ALL gates: fmt, clippy, tests, docs, coverage, complexity
scripts/bench.sh                                  # how fast the sim is: 8 hours on three ships (D90)
cargo run -p nighthawk-tui                        # run the game (needs a real terminal; see below)
cargo run -p nighthawk-tui -- --ship nighthawk    # new games on the big ship (D91)
cargo test --workspace                            # all tests (run from root, not a crate dir)
cargo test -p nighthawk-sim <name_fragment>       # a subset of tests
cargo fmt --all                                   # format
cargo clippy --workspace --all-targets -- -D warnings
cargo llvm-cov --workspace --show-missing-lines   # which lines no test reaches
lizard -l rust -C 10 -w crates/                   # functions over cyclomatic complexity 10
```

`scripts/check.sh` must pass before you commit. If cargo-llvm-cov or lizard
is missing, install them (`cargo install cargo-llvm-cov`, `pip install lizard`)
rather than accepting a skipped step.

## Architecture rules (do not break)

1. **The sim is pure.** No terminal, file I/O or clock in `nighthawk-sim`.
   Front-ends read files and pass text in. `Content::load(read_folder)`
   asks the front-end for each folder in `CONTENT_FOLDERS` as a list of
   `ContentFile { name, text }` and checks it all; then a map is parsed
   with `parse_map(&str, &content)`. They pass the seed in
   (`World::new(map, seed)`). A new kind of content is added in
   `crates/nighthawk-sim/src/content.rs` (and its own module) only; no
   front-end or test helper changes (D43). Its file shape derives
   `JsonSchema` and gets a schema in `src/schema.rs`; after changing any
   content type, regenerate `data/schema/` with
   `NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-sim --test schemas`.
   Never give Rust code knowledge of a particular piece of content (an id
   like `"door"` or `"weld"`): `tests/new_content.rs` fails if non-test
   code mentions riveting, and the same rule holds for everything else.
   `World`'s code may be split into child modules in `src/world/` (like
   `world/build.rs`, D75), which can use its private fields.
2. **The sim is deterministic (D22).** Randomness only via `GameRng`
   (`crates/nighthawk-sim/src/rng.rs`): add a new `Stream` variant with a
   new number for each new system; never renumber or reuse one; never use
   `rand`'s helpers, `rand::rng()` or the clock. New state goes into
   `World::state_hash`; a new field on a content type goes into that
   type's `hash_into`. Fixed lists that are hashed (`Effect`,
   `Vertical`) give each entry a never-reused `hash_id`; add new ones at
   the end.
   New state must also survive save/load (D23): it lives in `World`, so it's
   saved automatically. If it changes the save layout, bump `SAVE_VERSION` in
   `crates/nighthawk-sim/src/save.rs` and update the save-format test.
3. **`World::apply(Command) -> Vec<Event>` is the only way the world changes**,
   and the only place the clock (`seconds`) advances. Actions cost seconds
   (`STEP_SECONDS`, `CLIMB_SECONDS` and so on in `world.rs`; D29), and the world
   is simulated one second at a time. Failed actions, like bumping a wall,
   cost no time. Never add real-time ticking (D7).
4. **Positions are always 3D** (`Pos { x, y, z }`) (D8).
5. **Content is strict JSON:** `#[serde(deny_unknown_fields)]`, validated on
   load, with errors that name the exact location (D17).
6. **Default keys are plain keys**, with no kitty keyboard protocol required (D16).
7. **No `unsafe`** (forbidden in the workspace lints). **Single-player only** (D3).

## Agent tools

`agent-tools/` holds scripts that prevent common agent mistakes; see
[`agent-tools/tool-descriptions.md`](agent-tools/tool-descriptions.md).
Use them by default:

- **Read before editing with `agent-tools/show.py FILE PATTERN`.** It runs
  `cargo fmt` first, so what you read is what an edit must match.
- **Run the game with `agent-tools/play.py KEYS`** (see "Running the TUI
  headlessly" below), not hand-written tmux commands.
- **Edit existing files with `agent-tools/replace.py FILE`** and OLD/NEW
  blocks on standard input, not ad-hoc Python or `sed`. It formats, matches
  ignoring whitespace and rustfmt's trailing commas, refuses an OLD that
  matches nowhere or twice (pointing at the closest text), and writes all
  edits or none. `--all` replaces every match, for renames; a `...` line
  in OLD stands for everything between its first and last lines.
- **Check that a change leaves the game as it was with
  `agent-tools/compare.py`**: it plays random games (both ships, with
  wear, saves and loads) on an older commit and on the working tree, and
  says whether every command gave the same events, state hash and save.
  Run it after any speed-up, refactor or tidy-up (`--base HEAD` for just
  your uncommitted changes).
- **Update a snapshot with `agent-tools/bless.py TEST FILE CONST`** when a
  stored copy of some output (like `EXPECTED_SAVE` in `save.rs`) should
  change on purpose: it takes the failing test's actual value and writes
  it into the constant. Read the diff before committing.

When a mistake keeps recurring, consider a new tool: add it with tests in
`agent-tools/test_tools.py` and a section in `tool-descriptions.md`.

## How to work

- **Small steps.** Do the one roadmap step asked for, not the next three.
- **Tests come with the code.** Each piece of logic gets tests for its normal
  case, edge cases and every error path. Name tests as behaviour sentences.
  The sim crate is at 100% line coverage, so keep it there.
- **Quality gates are fixed.** Never raise thresholds in `clippy.toml` or
  `scripts/check.sh`, add `#[allow(...)]`, or delete, skip or weaken a test to
  get green. Fix the code instead: split functions, flatten nesting with
  helpers or iterators, and replace long `match` blocks with tables. If you
  truly believe a gate is wrong, ask the owner.
- **Comments are for a Rust learner.** The owner is learning Rust, so explain
  *why* in plain English and explain idioms the first time they appear.
- **Dependencies:** only maintained crates, pinned to exact versions with
  `cargo add name@x.y.z`. Use `ratatui::crossterm`, never a separate
  crossterm dependency.
- **Verify, don't assume.** After changing behaviour, run the game in tmux
  (recipe below) and look at the screen. Report real results, including
  failures.

## The golden determinism test

`crates/nighthawk-sim/tests/determinism.rs` compares a scripted game's
`state_hash` with a stored value. If your change *shouldn't* alter gameplay
and the test fails, you introduced a bug or non-determinism: fix it. If it
*should* (a new rule, roll or map change), update `EXPECTED_STATE_HASH` and
`EXPECTED_AMBIENT_COUNT` from the failure message, and explain why in the
commit message. Never "fix" it by loosening the test.

CI (`.github/workflows/ci.yml`) runs `scripts/check.sh` on Linux and the tests
on Linux and macOS, including this test in release mode. With `CI` set, the
check script fails on missing tools instead of skipping them.

## Running the TUI headlessly (tmux)

**Use `agent-tools/play.py`.** One command builds the game, plays a key
script in a private tmux session with a scratch save folder, prints the
screen (or just the lines you ask for) and cleans up:

```sh
agent-tools/play.py 'lelg{h*3}ehhx' --grep 'cut through|Pos'
agent-tools/play.py '{k*5}{l*23}>' '{show}' jjj --twice
```

The manual recipe below is what it does, for when you need something it
can't. The game needs a terminal. Use a private tmux socket so you never
touch the owner's sessions, and never run `tmux kill-server`:

```sh
cargo build -p nighthawk-tui
tmux -L nhtest new-session -d -s nh -x 100 -y 30 \
  "NIGHTHAWK_SAVE_DIR=/tmp/nh-saves ./target/debug/nighthawk-tui --seed 42"
sleep 1
tmux -L nhtest send-keys -t nh l l k .   # keys: right, right, up, wait
tmux -L nhtest capture-pane -t nh -p     # read the screen
tmux -L nhtest send-keys -t nh Q q       # leave without saving, then quit from the menu
```

**Always set `NIGHTHAWK_SAVE_DIR` to a scratch folder** when running the
game. Without it, quitting saves over the owner's real game. Tests must use
temporary folders too (`tempfile::tempdir()` with `SaveSlot::in_dir`), never
the default save folder.

With `--seed` the game skips the title menu and starts playing at once,
which is what scripted runs want. Without it, the title menu shows first:
press `n` for a new game. In a game, `q` saves and returns to the menu, and
`q` on the menu exits, so `q q` ends a session.

Pass `--seed` so the screen is reproducible: the same seed and keys give a
byte-identical `capture-pane`, which is an easy end-to-end determinism check.

To check error handling without a terminal, point the game at a bad data
folder: `NIGHTHAWK_DATA=/some/dir ./target/debug/nighthawk-tui`. It prints a
precise error and exits with code 1 before entering raw mode.

## Gotchas

- **Raw strings and `#`.** Map JSON is full of `#`. In Rust, `r#"..."#` ends at
  the first `"#`, and `r##"..."##` at the first `"##`. A row like `"#######"`
  contains both, so no delimiter is safe. In tests, build the JSON with
  `format!` from a `[&str]` of rows (see `test_world()` in
  `crates/nighthawk-sim/src/world.rs` and `crates/nighthawk-tui/src/ui.rs`).
- **Lizard misreads `'` inside raw strings.** It doesn't understand
  `r#"..."#`, so a `'` in one (like an open door's glyph in a legend) looks
  like the start of a character literal, and lizard thinks the function runs
  on for hundreds of lines: check.sh then fails on length, or hides a real
  complexity problem. Keep `'` out of raw strings in code it checks.
- **Test maps and content.** In the sim's unit tests, import
  `crate::map_file::parse_map_for_tests as parse_map`: it parses with a
  small test set (`Content::for_tests()`) of qualities (`LASER`, `WELD`,
  `SCREW`), actions (open, close, cut, repair, pick up, weld, take out,
  smash, dismantle, crank, 60 s, D78, and maintain, D89; their numbers are `OPEN`,
  `CLOSE`, `CUT`… `DISMANTLE`, `CRANK`, `MAINTAIN` in `crate::action::tests`), materials (steel and a hard
  alloy, both tagged `metal`),
  structures (one for each kind of tile, named for it
  it: `"wall"`, `"floor"`, `"door"`, `"open_door"`…, plus `"frame"`, a
  floor, `"lamp"`, a wall with light 20, `"airlock"`, a door with a
  breach interlock of 2 tiles, and `"airlock_open"`, `"generator"`, which
  supplies 100 W to the cable under it, `"dead_generator"`, and `"bulb"`,
  a light 20 drawing 10 W, dark without power, and `"space"`, deep space
  around a ship that isn't a box, `outside`), cables (D76: `"cable"`
  `=`, `"burnt"` `%`, which conducts nothing, `"switch_on"` `/` and
  `"switch_off"` `|`; lay them in a test map with a `wiring_legend` and
  each deck's `wiring` rows) and items
  (`"suit"`, worn on the `"body"`, with two 1 L pockets, `"cutter"` with LASER 1, `"scrap"`,
  `"lamp"` with light 2 and no cell; then `"cell"`, a 10 kJ power cell,
  `"torch"`, a light 3 lamp drawing 10 W, and `"saw"`, LASER 2 drawing
  100 W, both taking the cell; then `"boots"`, worn on the `"feet"`, 1.5 L,
  with a 100 ml pocket; then `"hood"`, worn on the `"head"`, a sealed suit
  using 10 ml a second, and `"canister"`, the 1 L oxygen canister it takes)
  and
  recipes (cutting a `"door"` or a `"wall"` leaves `"floor"`, in 60 s;
  repairing a `"hull_crack"` with 2 metal scrap makes a `"wall"` of the
  scrap's material, in 30 s; smashing a `"crate"` gives 0 to 2 scrap
  and dismantling it (SCREW 1) gives 3 steel and 1 hard-alloy scrap;
  smashing a `"cabinet"` gives nothing; repairing a `"frame"` with 1 scrap makes a `"door"`,
  in 20 s; welding a `"hull_crack"` with WELD 2 makes a `"wall"`, in 40 s;
  opening a `"door"` makes an `"open_door"` and closing turns it back, 2 s;
  opening an `"airlock"` makes an `"airlock_open"` and closing turns it
  back, 2 s each, and welding
  one with WELD 2 makes a `"wall"`, 40 s; repairing a `"dead_generator"`
  with 1 scrap makes a `"generator"`, 10 s; on cable, repairing `"burnt"`
  with 1 scrap makes `"cable"`, 30 s, dismantling `"cable"` (SCREW 1)
  takes it out for 1 scrap, 10 s, and opening `"switch_on"` makes
  `"switch_off"` and closing turns it back, 1 s)
  and crafts (craft 0 makes a `"cutter"` from 2 metal scrap, of the scrap's
  material, 60 s; craft 1 makes 2 `"lamp"`s from a scrap and a cutter
  with LASER 1, 30 s) and constructions (construction 0 builds a
  `"wall"` on `"floor"` from 2 metal scrap, of the scrap's material, with
  SCREW 1, 60 s; 1 builds a `"cabinet"` from 1 scrap, 30 s; 2 builds a
  `"bench"` from nothing, so it's always known, 10 s; 3 lays `"cable"`
  through a `"floor"` or a `"wall"` from 1 scrap, 5 s), and puts the
  player on
  `"floor"` if the legend doesn't say what `@` is. Test furniture: a
  `"crate"` in the way, a `"bench"` two tiles across that makes crafts
  within reach twice as fast (`crafting_speed_percent` 200), a walkable `"stool"` that is a bed (D80),
  a `"cabinet"` that blocks sight and holds 1 L, a `"dock"` that holds
  1 L, charges cells in it at 100 W and refills canisters at 100 ml a
  second, a `"pod"` two tiles across
  that revives you, a `"battery"` storing 1 kJ at up to 50 W, a
  `"crank"` giving 20 W while it's worked (D78), a `"heater"` drawing
  50 W at priority 4 with a 25 °C thermostat and a `"scrubber"` drawing
  30 W at priority 7 that scrubs 4 Pa of CO₂ a second (D79). Waste heat
  and breathing change the air and heat, so `Map::heat_added` and
  `Map::converted` keep the conservation tests balanced. Your body adds
  100 W to the air of your tile every second (D83, `body::BODY_HEAT_W`),
  so a small test room warms while you wait in it. Test wear (D89):
  the `"bulb"` (SCREW 1, repaired with 1 scrap), the `"heater"` (no
  tools) and `"cable"` (SCREW 1, 1 scrap) wear while running; the
  generator never does. To set a condition from outside the sim (TUI or
  integration tests), edit a save's text (see `tests/wear.rs`). Test rooms are dark
  (you see only the tiles beside you) unless their map has a light: put a
  `*` in a wall with `"*": "lamp"` in the legend. Integration tests share
  `crates/nighthawk-sim/tests/common/mod.rs`, which loads the real `data/`;
  every test file must call `common::start_world` so no helper is unused
  (never silence that with `#[allow]`).
- **`cargo test` inside a crate folder** only tests that crate. Run it from the root.
- **Rust 2024 edition.** Clippy prefers let-chains
  (`if let A = x && let B = y { }`) over nested `if let`.
- **`std::env::set_var` is `unsafe` in Rust 2024**, and `unsafe` is forbidden.
  Write functions that take paths or values as parameters instead of reading
  environment variables in tests (see `find_data_dir` in
  `crates/nighthawk-tui/src/content.rs`).
- **Editing map rows with scripts:** use exact string replacement. In `sed` and
  regex patterns `.` matches *any* character, and `.` is also the floor glyph,
  so a pattern meant for one row can silently rewrite others (it once punched
  holes in the outer walls). The content tests catch this, but don't rely on it.
- **`set -e` and `&&` in shell scripts.** Bash's stop-on-error mode ignores a
  failure on the left of `&&`, so `tool && echo ok` never fails a script. In
  `scripts/check.sh`, put each gate command on its own line. (This once let a
  complexity violation pass silently.)
- **The data folder** is found via `$NIGHTHAWK_DATA`, then `./data`, then the
  build-time repo path.

## Keeping docs in sync

Update these in the same commit as the code:

| Change | Update |
|---|---|
| Finished a roadmap step | Tick it in `docs/scoping/02-scope-and-roadmap.md` (M0 row) |
| Made a design, tech or process choice | Add a `D<n>` row to `docs/scoping/03-decisions.md` |
| Changed how to run, play or check | `README.md`, `TOOLING.md`, and this file if agents are affected |
| Changed a content format | `data/README.md` |

The markdown in this repository is the source of truth. The owner also
reviews the research and scoping docs in a commentable Claude Docs copy.
When your tools can reach it, mirror doc changes there too. When they can't,
say that the copy needs updating.

## Commits

- Code, tests and docs for one step go in one commit.
- Imperative summary line under about 72 characters, then a body listing what
  changed and why.
- Commit or push only to the branch you were told to use. Never force-push.
  Never commit `target/`.
- Before you report a step as done, `scripts/check.sh` must pass with no
  skipped steps, and you've seen the game run.
