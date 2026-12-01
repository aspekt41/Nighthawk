# Nighthawk

A terminal-native survival and base-building game where the systems run deep. It follows
the Dwarf Fortress / Cataclysm: DDA tradition and is built around the explore → find →
craft → build loop of Subnautica, Abiotic Factor and Minecraft.

**Status:** M3, building and power, is done, and M4, a bigger and more dangerous ship, is under way. M4.1 brings unease (D88): every second, each dark open tile you can see within 6 tiles wears on your nerves, so the sidebar's Nerve meter falls fast in the dark with no lamp, slower with one, and comes back in a lit room with the door shut or beside your stasis chamber. As it falls you grow uneasy, nervous, frightened and panicked, each slower at everything, on top of being tired; frightened, you can't sleep. Coming to at your chamber, you're never worse than halfway. M4.2 brings wear (D89): cable, lights, the generator, battery banks, the crank, the heater and the scrubber wear while they run, slowly when new and faster the more worn they are, and look mode says how worn they are. Maintain them (`M` in the interact menu) with the right tool, a soldering iron for wiring and lights, a screwdriver or wrench for machines, before they break; broken, they stop working, and repairing them takes parts as well. M4.3 makes the sim about 20 times faster with exactly the same game (D90): a night's sleep, or a long wait, is over in a blink (`scripts/bench.sh` measures it). M4.4a brings the big ship, *the Nighthawk* (D91): five hand-drawn decks of 64 × 32 (stasis and medical, crew quarters, maintenance, hydroponics, engineering and command), packed with about 820 pieces of furniture, 34 new kinds of it, new fittings (strip lights, junction boxes, blast doors, viewports, terminals that speak once powered) and new tools (a crowbar, a socket set, a multitool, an industrial laser cutter), with its own power to bring back on every deck. Start it with `--ship nighthawk`; the starting ship is still the default while the big one is played and trimmed. Still to come in M4: creatures, lore and warm clothing (D86). Hunger, thirst and a hydroponic grow tray moved to M5 (see [the roadmap](docs/scoping/02-scope-and-roadmap.md)). M3.6 lets you build a wall light into a bulkhead beside you (D87): run cable through that wall to a powered network and it lights your room, so you can switch your lamp off. Your body gives off 100 W of heat into the air around you (D83), so a small sealed room you're in slowly warms, and `@` shows each of your needs against your surroundings. Crafts and constructions now come to mind as soon as you've carried any one thing they use (D82), so the crafting and build screens are a list of goals: each says what it still needs. M3.5 adds sleep (D80). Every second awake builds sleep pressure, and the sidebar's Energy meter runs down from full to empty over 48 hours. Tired after 16 hours, everything you do takes 10% longer, then 25% after 24 hours, 50% after 36 and twice as long after 48; the log tells you at each step. `Z` sleeps until you're rested: the world goes on second by second, an hour asleep in a bunk makes up for two awake (a little less on the floor), and any warning (thin air, the cold, a leak) wakes you. M3.4 brings a space heater and an oxygen scrubber (D79). Every watt a machine draws ends up as heat in the air beside it, so the heater (300 W, cutting out at 20 °C) is a machine that's all heat, and even a lamp warms its corner. You breathe out CO₂ now, and the scrubber (150 W) turns it back into oxygen. The emergency generator's 400 W can't run both and the lights, so the heater, which matters least, browns out first: a battery bank or the crank makes up the difference, for a while. M3.3 sets watts against watts (D78): every second, each network's generators supply what its machines draw, a surplus charges battery banks and a shortfall drains them, and when even that's not enough, the least important machines switch off ("Not enough power"). Build a battery bank from four makeshift cells, and a hand crank you work with `m` for five minutes at a time: its 75 W, about what a person can keep up, lights the network and fills the bank with the rest. The power overlay draws a network kept going by batteries in yellow, and look mode says what a network has: the watts it wants and gets, what it's supplied and what its batteries hold. M3.2 is the ship's wiring (D77): cable runs hidden under the floors and through the walls, and `P` shows it on the power overlay, green where it's live, red where it's dead and magenta where it's cut. The generator, the lights and the power readout are machines on it, powered only while cable joins them to a running generator. The run to the side room's ceiling light is burnt out beside its wall: mend each burnt stretch with insulated cable and a soldering iron (`r`), and once the generator runs, the light comes on. You can lay cable (`B`, with a screwdriver), take it up again (`d`), and build switches, which you flip (`f`) to cut off what's beyond them. M3.1 is construction (D75): `B` opens the build screen, a list like the crafting screen of what you know how to build, learned the same way, by carrying anything it uses. Choose one, press Enter, then a direction, and it's built on the tile beside you: a partition wall of plates, pipe and fasteners, a door, an airlock door, a locker or a workbench, each with a wrench and time. A wrench takes a partition wall down again. M2, items and crafting, is done (M2.1 to M2.12). M2.10 is the generator rescue, the first real problem: you wake with emergency power off. The power readout by your chamber says the generator's main fuse has blown, and the passage to it, beyond an airlock, is venting through a hull breach (the air overlay, `a`, draws a venting space in red; look at an airlock door with `V` to read the gauges on each side). The airlock's breach interlock won't let a breach bleed the bay. Take the hull patch kit, hammer and spare fuse from the emergency locker beside the airlock and the screwdriver from your gear locker, patch the breach from inside the airlock, open both of its doors to let the bay's air into the passage, and fit the fuse at the generator: the light on its circuit comes on at once. Or go the quick way: put on the rescue suit from the emergency locker, cycle through the airlock (shut the inner door behind you first), cross the still-venting passage on its oxygen canister (the sidebar counts down the air it has left, and the log warns at half, a quarter and a tenth), fit the fuse and come back, leaving the breach for later. The airlock cycles: whichever door was left open shuts by itself before the other one opens, and your stasis chamber's oxygen line refills the suit's canister while you stand beside it. Before that, the stasis bay has your own empty stasis chamber beside where you wake, more along the walls, and bones and torn padding on the floor; the crew deck has bunks, mess tables, chairs and lockers. Furniture can cover several tiles, gets in your way (chairs don't), and lockers hide what's behind them. Lockers are containers: your gear (a laser cutter, a hand lamp and a screwdriver) is in a locker in view of where you wake, and you take it out with `e` then `t`. Any furniture can be smashed (quick, no tool, a random share of its materials) or dismantled with the screwdriver (slower, everything) into scrap of what it was made of: steel, aluminium, glass, polyester, copper. Only metal scrap patches the hull. And you can craft: carrying a kind of item for the first time gives you ideas, so your first scrap teaches you to grind a shiv (a blade, made of whatever scrap you used: steel, glass, even bone), and a shiv cuts fabric scrap into rags. Lockers work both ways (M2.5): `p` on the inventory screen puts what you carry into a locker beside you, and what's in a locker beside you counts when you craft or repair, tools and all, so you needn't carry everything. And power (M2.6): the laser cutter and the hand lamp run on power cells, CDDA-style. The cutter draws a kilowatt while it cuts (a door takes 120 kJ of a cell's 300), the lamp 20 W while it's switched on, and a cell that's too low won't do the job. On the inventory screen, `a` switches the lamp on or off, `r` loads the fullest cell you carry and `u` takes one out. Spare cells are scarce, but your own stasis chamber has a charging port: leave a cell, or the cutter, in it and it slowly fills. And hand tools (M2.7): rags twist into cordage, cordage and two scraps make a makeshift hammer, and the hammer beats scrap into metal plate and soft metal into wire. Plate becomes a pry bar, which levers open the jammed cabin door upstairs; a wrench, which unbolts bunks and lockers; or, with wire and a rag, a hull patch kit, the only thing that now seals a breach. And clothes (M2.8a): you wake in a jumpsuit and deck shoes, with heavier work boots (a sheath in one holds a blade) in a crew-deck locker, and you can sew a sling pack from fabric scrap and cordage that carries 8 L, more than all your pockets. `W` opens the wear screen: what you wear and what you could put on, from your pockets, the floor or a locker beside you; one thing per slot, so the boots mean taking off the shoes. The inventory lists what you wear as well as what you carry: `e` takes a closer look at the highlighted thing (everything about it, and only the keys that apply to it), and `i` moves it to another pocket. And more to make (M2.11b): with a hammer, a plate becomes metal pipe and scrap becomes fasteners; plastic and rags make sealant tape, which wraps wire into insulated cable; glass and a rag grind into a lens. From those: a knife, a hacksaw (it cuts doors with no cell to run down, as the laser cutter does), a soldering iron, which turns salvaged circuitry from the stasis chambers into a circuit board and glass and wire into a fuse, a work lamp, a makeshift cell (the battery paste is in the emergency lights, which a screwdriver takes apart) and a welding torch, which welds a hull breach shut with a metal plate (`w`). And a workbench (M2.11c): the stasis bay's side room, behind the door west of where you wake, has one (`╤`), and anything you make standing beside it takes half the time; the crafting screen says so. And help (M2.11d): `?` shows the keys you can press wherever you are, and a second tab lists what the crafts you know use and where you've seen each to be had; the log tells you when something you pick up gives you ideas for new crafts. And the last two crafts (M2.12): a hand lamp, and a spare oxygen canister for the rescue suit; a test proves every one of the 25 crafts can be made on the ship from a fresh start. Before it, M1 (the soak test and performance budget wait for M5, D51), which ended with M1.8, field of view and light: you see only what's in your line of sight, and everything you've seen stays on the map, dimmed, as you last saw it. The ship is dark: a few emergency lights still glow, and away from them you see only what's right around you, unless you pick up the hand lamp lying near where you wake. Before it, M1.7d and a refactor so that everything in the game is data: new structures, tools, actions and recipes need only JSON (see [`data/README.md`](data/README.md#how-to-add-things)). A title menu, save and load, a clock in real seconds, air (O2, N2 and CO2) that evens out across every connected space each second, hull breaches that vent it to space, heat that moves with the air and leaks out through the hull, breath and warmth meters that run down in thin or cold air, structures (bulkheads, doors, hull plating) made of materials with real properties, items to pick up and carry in your jumpsuit's four pockets, a laser cutter that cuts through aluminium doors, scrap to patch hull cracks and mend cut doors with (look at any tile with `V`, act on one with `e`), and two decks to explore, the Stasis bay (with a small side room behind a shut door) and the Crew quarters above it (with doors to open and close), joined by a ladder (loaded from [`data/maps/aft_ring.json`](data/maps/aft_ring.json)), while the ship creaks around you. Every game comes from a seed, so the same seed and moves replay exactly. See [Running it](#running-it).

## Documents

### Research
- [01 — Genre landscape](docs/research/01-genre-landscape.md): what the reference games do well, what to take from each, and the gap Nighthawk fills
- [02 — Progression loop design](docs/research/02-progression-loop-design.md): how the explore/craft/build loop works, gating types, making the base matter, which simulation layers to build
- [03 — Terminal tech stack](docs/research/03-terminal-tech-stack.md): language and framework comparison, architecture, library versions as of Nov 2026, the terminal as a platform

### Scoping
- [01 — Game concepts](docs/scoping/01-game-concepts.md): four candidate concepts, a scored comparison, and the recommendation
- [02 — Scope and roadmap](docs/scoping/02-scope-and-roadmap.md): vision, pillars, non-goals, the MVP vertical slice, milestones and risks
- [03 — Decision log](docs/scoping/03-decisions.md): every decision made so far, with the reasoning
- [04 — M3 handoff](docs/scoping/04-m3-handoff.md): where the game stands after M2, what M3 must deliver, and the first proposal and questions that led to D74
- [05 — M4.3 plan](docs/scoping/05-m4.3-plan.md): the target (8 hours of sleep in 5 s on a ship of five 64 × 32 decks), the measured baseline and profile, and the tasks to get there (D90)
- [06 — Map and save storage](docs/scoping/06-map-storage-experiment.md): an experiment with SQLite, a level editor, layered maps and ships of any shape, with measurements and the choices left to make (D92)

## Current direction (decided)

- **Concept:** *Nighthawk*. You wake alone on a drifting, dead starship and take it back one sealed, powered and pressurised room at a time. Base expansion and world progression are the same mechanic.
- **Stack:** Rust, with ratatui + crossterm for the terminal UI. The simulation core is a deterministic library crate with no I/O, and it can also target the browser (Ratzilla/WASM) and SSH later.
- **Play model:** a single avatar, turn-based: each action takes a set number of seconds (a step 3 s, a ladder 20 s), and the world is simulated one second at a time on 1 m tiles. Air, heat and power are simulated per tile.

## Reviewing

The same documents are also published as a commentable Claude doc, *Nighthawk: Research & Scoping*, with one tab per file. Feedback can be left there as comments. The markdown files in this repo stay the source of truth, and any changes made through review are copied back here.

## Running it

You need [rustup](https://rustup.rs). The Rust version is pinned in `rust-toolchain.toml` and installs itself on first use. Full setup, including Debian packages and tmux settings, is in [TOOLING.md](TOOLING.md).

```sh
cargo run -p nighthawk-tui                  # opens the title menu
cargo run -p nighthawk-tui -- --seed 42     # skip the menu and play a specific ship
cargo run -p nighthawk-tui -- --ship nighthawk   # new games on the big ship (M4.4)
cargo run -p nighthawk-tui -- --edit aft_ring    # the level editor (an experiment)
cargo test                                  # run all tests
```

**Title menu:** `j`/`k` or arrows to move, Enter to choose, or `n` (New game),
`c` (Continue), `e` (Edit a ship), `q` (Quit). Continue is greyed out until
you've saved.

**The level editor** (an experiment in how maps are stored and edited):
`e` on the title menu opens the ship new games start on (with `--ship`,
that ship), and `--edit <ship or file>` opens a ship in `data/maps/` by
name or any map file by path (one with a `/` or ending in `.json`). It
shows a whole deck in full light, with a cursor and a panel describing the
tile under it: its structure and material, cable, furniture and what's in
it, and items on the floor. `hjkl` or the arrows move the cursor, `HJKL`
eight tiles, `<` and `>` change deck. `p` picks what to paint from
everything in the content (type to narrow the list, arrows to choose,
Enter to take it): a structure, a material, furniture, an item or a kind
of cable. Space (or Enter) paints it at the cursor, `d` puts the pen down
so every step paints, `x` erases (furniture, else items, else cable), `t`
turns furniture, `i` puts the picked item in the furniture under the
cursor, `@` moves where the player starts, `a` sets the deck's starting
air (pressure % and °C), `w` shows the cable under everything. `/` finds
everything whose id or name contains what you type, including items in
lockers (so `laser_cutter` lights up the lockers holding laser cutters),
and `n` and `N` jump between them, deck to deck. `u` undoes (up to 50
changes). `S` saves over the file it came from, only after checking the
written file loads back as exactly the map you edited; anything a map
file can't say is refused with the reason. `T` play-tests: a new game on
the map as it is, never saved, and `q` comes back to the editor. `q`
leaves (asking first if there are unsaved changes, `Q` leaves anyway),
`?` lists the keys.

**In a game:** arrows, `hjkl` + `yubn` (vi keys) or the numpad to move; `.` or `5`
to wait; `>` to climb a ladder up and `<` to climb down (ladders are drawn with
the same characters); walk into a door to open it,
`c` then a direction to close one; `a` to show or hide the air overlay, `t` the
heat overlay and `P` the power overlay (the ship's hidden wiring); `V` to look at any tile (what it is, what it's made of, what cuts it; out of sight, only what you remember; Esc to stop); `e` to interact: move the cursor onto a tile and press the key of an action (`o` open, `c` close, `x` cut, `r` repair, `g` pick up, `t` take out of a locker, `s` smash furniture, `d` dismantle it with a screwdriver or wrench, `p` pry open a jammed door, `w` weld a hull crack or breach shut, `f` flip a power switch, `m` work a hand crank, `M` maintain something worn; Enter for the first that's possible), and anything out of reach or needing a tool or scrap says why; `i` for your inventory (`j`/`k` to choose, `e` to look closer at it, `i` to move it to another pocket, `d` to drop, `p` to put it in a locker beside you, asking which way if there are several, `W` to put it on or take it off, `a` to switch a lamp on or off, `r` to load a cell, `u` to take one out, Esc or `q` to close); `C` to craft (everything you know how to make, `j`/`k` to choose, Enter to make it, Esc to close; when two or more different things at hand could go into it, like steel or glass scrap for a shiv, it asks which to use first); `B` to build (everything you know how to build, `j`/`k` to choose, Enter then a direction to build it on the tile beside you that way, Esc to close; as with crafting, if two or more different things at hand could go into it, like steel or aluminium plate, it asks which first); `/` to move items (what's on the floor of your tile and the eight around it and in the lockers there on the left, your pockets on the right; `j`/`k` to choose, Tab, `h` or `l` to switch sides, Enter moves the highlighted item across and `,` the whole stack of ones just like it; what leaves your pockets goes to the place highlighted on the left, so you can put things down exactly where you want; Esc to close); `@` to see how you're doing (each need beside what's around you: the oxygen you breathe against what you need, how warm it feels against how warm you need it, how fast each meter is moving and when it would knock you out, how long you've been up and when you'll tire next; Esc to close); `W` to wear (what you have on and what you could put on, Enter to take off or put on, Esc to close); `?` for help (the keys you can press where you are, and the ingredients of what you can craft; Tab switches tabs, Esc closes); `Z` to sleep until you're rested (only once you've been up a couple of hours; faster beside a bunk, and anything but the ship's creaks wakes you); `S` to save; `q` to save and return to the menu; `Q` to return without
saving; Ctrl-C to save and exit.

**Staying alive:** the sidebar's **Breath** meter refills in good air and
runs down when oxygen is thin (in vacuum it lasts about 36 seconds). Hull
damage (`x` cracks, `X` breaches) vents air to space; a closed door keeps a
leak to its own room. The **Warmth** meter refills in air of 10 °C or more
and runs down in colder air (at −20 °C it lasts about an hour). The crew
quarters are far below freezing, and cold air spreads out of a room you
open, so close doors behind you. If either meter runs out you black out:
a box offers to wake up or quit. Waking up puts you beside your own stasis
chamber half an hour later, with everything you had; while you stand beside
it, its emergency air and heat keep you breathing and warm, however bad the
air around it. Quitting saves the game, blackout and all. If your chamber is
gone (you can take it apart), nothing can pull you back.

The game saves to one slot: `~/.local/share/nighthawk/save.json` on Linux,
`~/Library/Application Support/nighthawk/save.json` on macOS, or the folder in
`$NIGHTHAWK_SAVE_DIR`.
Time only passes when you act, so it's safe to leave running in tmux. The seed is shown in the sidebar and in the first log line.

Recommended `~/.tmux.conf` lines for the primary setup (macOS terminal → SSH → Debian → tmux):

```tmux
set -sg escape-time 10                              # Esc responds immediately
set -as terminal-features ',xterm-256color:RGB'     # truecolor passthrough
set -as terminal-features ',xterm*:sync'            # synchronized output (tmux 3.4+)
```

## Quality checks

One command runs every check (formatting, lints, tests, docs, coverage of at
least 90%, and cyclomatic complexity of at most 10) and stops at the first failure:

```sh
scripts/check.sh
```

How to install and use each tool is in [TOOLING.md](TOOLING.md).

How fast the sim is (D90): `scripts/bench.sh` times 8 hours of game time
on a big benchmark ship, today's ship and the Nighthawk, in a release build, and
prints the state hash each ends in. A change that should only make the
sim faster must leave the hashes as they were. TOOLING.md says how to
profile with callgrind.

## Contributing

- [CONTRIBUTING.md](CONTRIBUTING.md): the rules, workflow and definition of done, for everyone
- [TOOLING.md](TOOLING.md): installing and using cargo, rustfmt, clippy, tests, coverage and complexity tools
- [ARCHITECTURE.md](ARCHITECTURE.md): how the code is laid out, how a command changes the world, and where new things go
- [AGENTS.md](AGENTS.md): instructions for AI coding agents ([CLAUDE.md](CLAUDE.md) imports it)

## Layout

```
crates/
  nighthawk-sim/   the game: world state, rules, no I/O (deterministic, testable)
  nighthawk-tui/   the terminal front-end: input, drawing, message log, file loading
  nighthawk-ship/  experiment: ask a map or save questions in SQL (nighthawk-ship help)
data/              game content as JSON, all of it: structures, materials, items,
                   tool qualities, actions and recipes (see data/README.md, which
                   has a how-to; data/schema/ lets editors check the files);
                   data/tui/ is the terminal game's own: its tile set (each
                   thing's glyph and colour) and the key for each action
docs/              research, scoping and the decision log
scripts/check.sh   every quality check in one command
scripts/bench.sh   how fast the sim is: 8 hours of game time on three ships
agent-tools/       helper scripts for AI agents (see agent-tools/tool-descriptions.md)
rust-toolchain.toml  the pinned Rust version
```
