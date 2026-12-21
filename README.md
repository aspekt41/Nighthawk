```text
  _   _   ___    ____   _   _   _____   _   _      _     __        __  _  __
 | \ | | |_ _|  / ___| | | | | |_   _| | | | |    / \    \ \      / / | |/ /
 |  \| |  | |  | |  _  | |_| |   | |   | |_| |   / _ \    \ \ /\ / /  | ' /
 | |\  |  | |  | |_| | |  _  |   | |   |  _  |  / ___ \    \ V  V /   | . \
 |_| \_| |___|  \____| |_| |_|   |_|   |_| |_| /_/   \_\    \_/\_/    |_|\_\

   .             *                       .                   +             .
          +                 .                       .                 *
                _______________________________________________
       ________/  [ ]  [ ]  [ ]  [ ]  [ ]  [@]  [ ]  [ ]  [ ]  \_______
  ))==|        |                                                       \____
  ))==|   []   |  [ ]  [ ]  [ ]  [ ]  [ ]  [ ]  [ ]  [ ]  [ ]  [ ]   _______)
  ))==|________|_________________/\/     \/\________________________/
               \_______________/   .  '    \_____________________/
       *                        '    #  ,     .                         .
               .              .   =    '   .          *
```

You wake beside your stasis chamber on the *Nighthawk*, a long-haul starship
that has drifted dark for who knows how long. Emergency power is offline, the
passage to the generator is venting into space, and you seem to be the only
one awake. Take the ship back one sealed room at a time: patch the hull, get
air, heat and power flowing again, and salvage, craft and build your way
deeper in, where the reclaimed rooms are your base.

## What it is

- A turn-based survival and base-building game for the terminal, in the
  tradition of Dwarf Fortress and Cataclysm: DDA, with the explore, find,
  craft and build loop of Subnautica and Abiotic Factor.
- Deep systems: air, heat and power are simulated on every 1 m tile, one
  second at a time, and time only passes when you act.
- Written in Rust with [ratatui](https://ratatui.rs). The rules live in a
  pure, deterministic library, so the same seed and moves replay exactly.
- **Status:** early and in active development. Milestones M0 to M3 are done
  (the world, items and crafting, building and power). M4, a bigger and more
  dangerous ship, is under way: the big ship, the Nighthawk, is where new
  games start, while creatures, lore and warm clothing are still to come.
  See [the roadmap](docs/scoping/02-scope-and-roadmap.md).

## Install and play

You need [rustup](https://rustup.rs); the Rust version is pinned in
`rust-toolchain.toml` and installs itself. Full setup (Debian packages, tmux
settings) is in [TOOLING.md](TOOLING.md). From the repository root:

```sh
cargo run -p nighthawk-tui                       # the title menu
cargo run -p nighthawk-tui -- --seed 42          # straight into a game, from seed 42
cargo run -p nighthawk-tui -- --ship aft_ring    # new games on the small ring
cargo run -p nighthawk-tui -- --edit aft_ring    # the level editor
cargo run -p nighthawk-tui -- --help             # every option
```

Or play in a browser, on this computer or a phone:

```sh
cargo run --release -p nighthawk-server                                    # then open http://localhost:8080
cargo run --release -p nighthawk-server -- --listen "$(tailscale ip -4)"   # for your Tailscale devices
```

With the second, open `http://<this machine's name>:8080` on any of your
Tailscale devices, this one included. It picks a desktop or phone page; a link
on each switches. There's no password: whoever can reach the port can play. The
browser and the terminal share one saved game, but not both at once. So far you
can look around, move and act on what's beside you; the inventory, crafting and
building come next ([plan](docs/scoping/07-web-plan.md#steps)).

New to the game? [New players](docs/new-players.md) walks you from waking up
to a sealed, lit, powered room with air that lasts.

- **Ships** are in `data/maps/`: `nighthawk` (the default, five decks of
  64 x 32), `aft_ring` (a small two-deck ring) and `shuttle` (a small, oddly
  shaped test ship).
- **Title menu:** `n` new game, `c` continue, `e` edit a ship, `q` quit.
- **In a game:** press `?` for the keys you can use where you are. Move with
  the arrows, `hjkl`/`yubn` or the numpad. `q` saves and returns to the menu,
  `Q` returns without saving, Ctrl-C saves and exits.
- **Saving:** one save slot, in `~/.local/share/nighthawk/` on Linux (or
  `$XDG_DATA_HOME/nighthawk/`) or `~/Library/Application Support/nighthawk/`
  on macOS. Set `NIGHTHAWK_SAVE_DIR` to use another folder; do that for test
  runs, so you don't overwrite your real game.
- **The level editor** (`--edit` takes a ship's name or a path to a map file,
  or press `e` on the title menu) paints structures, furniture, items and
  cable; `?` lists its keys, `T` play-tests the map and `S` saves over the
  file it opened.

## Checks

`scripts/check.sh` runs every quality gate (formatting, clippy, tests, docs,
coverage and complexity) and must pass before a commit; `cargo test
--workspace` runs just the tests. [TOOLING.md](TOOLING.md) explains each tool,
and `scripts/bench.sh` measures how fast the sim is.

## Documents

- [New players](docs/new-players.md): a first-game walkthrough, from waking up to a stable room
- [CONTRIBUTING.md](CONTRIBUTING.md): rules, workflow and definition of done
- [TOOLING.md](TOOLING.md): installing and using the tools
- [ARCHITECTURE.md](ARCHITECTURE.md): how the code fits together and where new things go
- [AGENTS.md](AGENTS.md): instructions for AI coding agents ([CLAUDE.md](CLAUDE.md) imports it)
- [data/README.md](data/README.md): the content format, and how to add things
- Scoping: [game concepts](docs/scoping/01-game-concepts.md),
  [scope and roadmap](docs/scoping/02-scope-and-roadmap.md),
  [decision log](docs/scoping/03-decisions.md),
  [M3 handoff](docs/scoping/04-m3-handoff.md),
  [M4.3 plan](docs/scoping/05-m4.3-plan.md),
  [map storage experiment](docs/scoping/06-map-storage-experiment.md),
  [browser version and API](docs/scoping/07-web-plan.md)
- Research: [genre landscape](docs/research/01-genre-landscape.md),
  [progression loop](docs/research/02-progression-loop-design.md),
  [terminal tech stack](docs/research/03-terminal-tech-stack.md)

## Layout

```text
crates/nighthawk-sim/    the game rules: pure, deterministic, no I/O
crates/nighthawk-api/    what front-ends share: words, saves, loading data, the API
crates/nighthawk-tui/    the terminal front-end and level editor
crates/nighthawk-server/ the browser version: a small web server and its pages
crates/nighthawk-ship/   a tool to query maps and saves with SQL
data/                    all content as JSON (data/tui/ holds glyphs and keys, data/web/ pictures)
docs/                    research, scoping and the decision log
scripts/                 check.sh (every gate) and bench.sh (sim speed)
agent-tools/             helper scripts for AI agents
```
