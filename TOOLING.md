# Tooling

Installing and using every tool, for someone new to Rust. Workflow and rules
are in [CONTRIBUTING.md](CONTRIBUTING.md); code layout in
[ARCHITECTURE.md](ARCHITECTURE.md). Run everything from the repository root.

## Setup

**Rust** via [rustup](https://rustup.rs). [`rust-toolchain.toml`](rust-toolchain.toml)
pins the version (1.97) with `rustfmt`, `clippy` and `llvm-tools-preview`;
rustup fetches it on the first `cargo` run here.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
sudo apt install build-essential   # Debian: the C linker Rust needs
cargo --version                    # cargo 1.97.x
```

**Quality tools** (Debian: `sudo apt install pipx` first):

```sh
cargo install cargo-llvm-cov --locked   # coverage
pipx install lizard                     # complexity (or: pip install lizard)
```

**tmux** (`sudo apt install tmux`), then add to `~/.tmux.conf` and run
`tmux source ~/.tmux.conf`:

```tmux
set -sg escape-time 10                              # Esc responds immediately
set -as terminal-features ',xterm-256color:RGB'     # truecolor passthrough
set -as terminal-features ',xterm*:sync'            # synchronized output (tmux 3.4+)
```

**Editor:** install rust-analyzer (inline errors, go-to-definition,
format-on-save); it reads the same toolchain file.

## Build and run

```sh
cargo run -p nighthawk-tui                              # debug build; title menu
cargo run -p nighthawk-tui -- --seed 42                 # skip the menu (args after --)
cargo run -p nighthawk-tui -- --ship aft_ring           # new games on the small ring (the Nighthawk is the default)
cargo run -p nighthawk-tui -- --edit /tmp/copy.json     # level editor on a map file
cargo run -p nighthawk-tui --release                    # optimised
cargo run --release -p nighthawk-server                 # play in a browser at http://localhost:8080
cargo build --workspace
cargo check --workspace                                 # type-check only, fastest
```

- `-p <name>` picks a crate: `nighthawk-sim`, `nighthawk-api`, `nighthawk-tui`,
  `nighthawk-server`, `nighthawk-ship`.
- `target/` is git-ignored; `cargo clean` deletes it.
- Data folder: `$NIGHTHAWK_DATA`, else `./data`, else the build-time path. The
  TUI's tiles and keys are in `data/tui/` (see `data/README.md`).
- Saves: `~/.local/share/nighthawk/save.json` (Linux),
  `~/Library/Application Support/nighthawk/save.json` (macOS), readable JSON.
  **Set `NIGHTHAWK_SAVE_DIR=/tmp/nh-saves`** for test runs so you don't
  overwrite your game.
- The editor's `S` saves over the file it opened: copy a map first
  (`cp data/maps/aft_ring.json /tmp/copy.json`). `?` lists its keys.
- Garbled terminal after a crash: type `reset`.

## Checks

| Tool | Command | Notes |
|---|---|---|
| tests | `cargo test --workspace` | From the root: inside a crate folder it tests only that crate |
| rustfmt | `cargo fmt --all` / `cargo fmt --all -- --check` | Default style, no config |
| clippy | `cargo clippy --workspace --all-targets -- -D warnings` | `--fix --allow-dirty` applies safe fixes; `--explain <lint>` explains |
| rustdoc | `cargo doc --workspace --no-deps --open` | Check script makes warnings errors (broken links fail) |
| coverage | `cargo llvm-cov --workspace --summary-only` | Add `--show-missing-lines`, `--html` (`target/llvm-cov/html/index.html`) or `--open` |
| complexity | `lizard -l rust -C 10 -w crates/` | Drop `-C 10 -w` for every function |

**Tests.** Subsets: `cargo test -p nighthawk-sim`, `cargo test map_file` (name
fragment), `cargo test -- --nocapture` (show `println!`). A test is a
`#[test]` function that returns without panicking. Unit tests sit in
`#[cfg(test)] mod tests` at the bottom of a file; integration tests in a crate's
`tests/`. Regenerate schemas:
`NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-sim --test schemas`, and
`NIGHTHAWK_WRITE_SCHEMAS=1 cargo test -p nighthawk-tui schemas` for
`data/tui/schema/`.

**Clippy limits** (`clippy.toml`; lints in the root `Cargo.toml`
`[workspace.lints]`): functions at most 60 lines, nesting 4, cognitive
complexity 15 (a rough guard), `unsafe` forbidden. Fix the code; an
`#[allow(...)]` needs a comment saying why.

**Coverage** gate: at least 90% of lines. The sim stays near 100%; the TUI
misses little (`main()` and the input loop need a terminal). Over SSH use
`--show-missing-lines`. Read the **Lines** column.

**Complexity (CCN)** counts independent paths (each `if`, `match` arm, loop,
`&&`, `||` adds one). Gate: no function over 10. Split it, or turn a long
`match` into a lookup table. Rows read `NLOC CCN token PARAM length
function@start-end@file`.

### All checks at once

```sh
scripts/check.sh
```

Runs fmt, clippy, tests, docs, coverage (cleans stale data first), complexity,
then the Python tests of `agent-tools/`, stopping at the first failure. Run it
before every commit. Locally a missing tool (llvm-cov, lizard, python3) is
skipped with a hint; with `CI` set it fails instead. Use `CI=1 scripts/check.sh`
to be sure nothing is skipped.

### Determinism golden test

```sh
cargo test -p nighthawk-sim --test determinism
cargo test --release -p nighthawk-sim --test determinism
```

A fixed script must end at a stored `state_hash`. On failure, a game you didn't
mean to change means a bug; an intended change (rule, roll, map) means pasting
the new `EXPECTED_STATE_HASH` / `EXPECTED_AMBIENT_COUNT` and explaining in the
commit. Replay a game from the sidebar seed with
`cargo run -p nighthawk-tui -- --seed <n>`.

### Speed: benchmark and profile (D90)

```sh
scripts/bench.sh               # 8 hours on the benchmark ship, today's ship and the Nighthawk
scripts/bench.sh nighthawk     # one ship (also: bench, today)
scripts/bench.sh today 2       # today's ship, 2 hours
```

Prints seconds taken and the final state hash. After a speed-up the time should
fall and the **hash must not change**. Timings vary by machine: compare on one
machine (CI only checks it runs). To see where time goes, use callgrind
(`apt-get install valgrind`), slow but exact, so use 1 hour:

```sh
CARGO_PROFILE_RELEASE_DEBUG=true cargo build --release -p nighthawk-sim --example bench_sleep
valgrind --tool=callgrind --callgrind-out-file=/tmp/callgrind.out \
    target/release/examples/bench_sleep bench 1
callgrind_annotate --inclusive=yes /tmp/callgrind.out | head -40
```

`--inclusive=yes` counts each function with what it calls. For a refactor or
speed-up, also run `agent-tools/compare.py` (below).

### Heat over days (D96)

Heat soaks into walls over hours and leaves the ship over weeks, too slowly
for a test. To see how warm the Nighthawk's stasis bay stays (sealed, lit,
with a scrubber, as the new players' guide leaves it) when tuning the
constants in `crates/nighthawk-sim/src/heat.rs`:

```sh
cargo run --release -p nighthawk-sim --example heat_soak             # 3 days, every 6 hours
cargo run --release -p nighthawk-sim --example heat_soak -- 14 24     # 2 weeks, daily
```

## Continuous integration

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs on every push and
pull request:

| Job | Runs on | Does |
|---|---|---|
| All checks | Linux | `scripts/check.sh` with every tool installed |
| Tests and determinism | Linux, macOS | `cargo test --workspace`, then the golden test in release mode (matching proves the game is identical across machines), then `scripts/bench.sh` |

## Playing headlessly

`agent-tools/play.py` builds the game, plays a key script in a private tmux
session with scratch saves, prints the screen and cleans up:

```sh
agent-tools/play.py '{k*5}{l*23}>' --grep Pos
agent-tools/play.py 'lelg{h*3}ehhx' --grep 'cut through|Pos'
```

Options: `--seed N` (default 42), `--no-seed` (title menu), `--size WxH`
(default 80x24), `--save-dir`, `--data`, `--ship`, `--edit FILE` (use a copy),
`--lines A:B`, `--grep REGEX`, `--twice` (determinism check), `--no-build`.
Keys go in braces (`{Enter}`, `{Esc}`, `{wait:5000}`). Every agent tool is
described in [`agent-tools/tool-descriptions.md`](agent-tools/tool-descriptions.md).

Manually, on a private socket (`-L nhtest`) so your own sessions are safe:

```sh
cargo build -p nighthawk-tui
tmux -L nhtest new-session -d -s nh -x 100 -y 30 "NIGHTHAWK_SAVE_DIR=/tmp/nh-saves ./target/debug/nighthawk-tui --seed 42"
tmux -L nhtest send-keys -t nh l l k .      # right, right, up, wait
tmux -L nhtest capture-pane -t nh -p        # print the screen
tmux -L nhtest send-keys -t nh Q q          # leave without saving, then quit the menu
```

Never `tmux kill-server`.

## The browser version

```sh
NIGHTHAWK_SAVE_DIR=/tmp/nh-saves cargo run -p nighthawk-server -- --seed 42 --port 8123
curl -s localhost:8123/api/scene                       # what you can see and do, as JSON
curl -s localhost:8123/api/panel -H 'Content-Type: application/json' -d '"inventory"'
curl -s localhost:8123/api/overlay/heat                # or air, or power
```

- `--help` lists the options. `/desktop` and `/phone` choose a page and
  remember it; `/` guesses the first time.
- The pages (`crates/nighthawk-server/page/`) are plain HTML, CSS and
  JavaScript with no build step, but they're built into the program: rebuild
  after changing one. `data/web/` is read at startup: restart after changing it.
- "Another Nighthawk is already using the saves": a terminal game or a server
  is running on that save folder. Close it, or set `NIGHTHAWK_SAVE_DIR`.
- "Nighthawk only answers to this machine's own name or address": the page was opened by a name a public website
  could have: use the machine's name, IP address or MagicDNS name.

## Asking a ship questions (`nighthawk-ship`)

An experiment: loads a map, save or ship database into in-memory SQLite so you
can query it in SQL. `tables` lists tables; they are described in
`crates/nighthawk-ship/src/schema.sql`. `draw` takes glyphs from
`data/tui/tiles.json`. Also needed after hand-editing a shipped map.

```sh
cargo run -q -p nighthawk-ship -- find data/maps/nighthawk.json laser_cutter
cargo run -q -p nighthawk-ship -- holding data/maps/nighthawk.json power_cell
cargo run -q -p nighthawk-ship -- draw data/maps/aft_ring.json 0 \
    "SELECT x, y, z FROM item_places WHERE kind = 'scrap'"   # marks each tile
cargo run -q -p nighthawk-ship -- sql /tmp/nh-saves/save.json "SELECT * FROM rooms"
cargo run -q -p nighthawk-ship -- rewrite data/maps/aft_ring.json   # the map, as the game writes it (in ids)
```

## Dependencies

```sh
cargo add serde@1.0.229 --features derive -p nighthawk-sim   # pinned exact version
cargo add --dev tempfile@3.27.0 -p nighthawk-tui             # test-only
cargo tree -p nighthawk-tui                                  # what depends on what
cargo update                                                 # within allowed versions
```

Check on [crates.io](https://crates.io) that a crate is maintained (recent
release, real downloads) and pin the current version. `Cargo.lock` is committed.
Use `ratatui::crossterm`, never a separate crossterm.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `linker 'cc' not found` | `sudo apt install build-essential` |
| Terminal garbled after a crash | `reset` |
| Esc slow in tmux | `set -sg escape-time 10` |
| Colours washed out in tmux | Add the `RGB` line from Setup |
| `could not find the data folder` | Run from the repo root, or set `NIGHTHAWK_DATA` |
| Test string full of `#` won't compile | [AGENTS.md gotchas](AGENTS.md#gotchas) |
| llvm-tools missing | `rustup component add llvm-tools-preview` |
| Coverage marks tested code missed | `cargo llvm-cov clean --workspace` |
| Determinism test fails | See Determinism golden test above |
