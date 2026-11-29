# Handoff: starting M3, building and power

M2 (items and crafting) ended with decision D73. This page is for whoever
starts M3, most likely an agent with no memory of the work so far. It
says where the game stands, what M3 has to deliver, a plan proposed for
the owner to confirm, and the questions only the owner can answer.

The other docs remain the source of truth: [AGENTS.md](../../AGENTS.md)
for how to work, [the decision log](03-decisions.md) for every choice
made (D1–D73), and [the roadmap](02-scope-and-roadmap.md) for the
milestones. Where this page and those disagree, they win, and this page
should be corrected.

## 1. Before you write any code

1. Work from `master` with the M2 pull request merged. If your session
   gives you a branch to push to, use that one. A branch for M3,
   `claude/m3-building-and-power`, was opened at the same commit as the
   M2 pull request. It only helps if that pull request was merged with a
   merge commit or by rebasing. If it was squashed, start M3 from
   `master` instead.
2. Read AGENTS.md all the way through. It has the architecture rules (a
   pure, deterministic sim; content as data; `World::apply` as the only
   way the world changes), the quality gates, the agent tools and the
   gotchas.
3. Read the decision log. For M2 work that M3 builds on, see D52–D73,
   especially D53 (furniture), D57 (within reach), D59 (power cells),
   D64–D66 (the generator rescue and circuits) and D71 (the workbench).
4. Run `scripts/check.sh`. At the end of M2 it passes with 824 tests,
   about 99.5% line coverage and no function over cyclomatic complexity
   10.
5. The plan is agreed and recorded as D74. M3.1 (construction, D75), M3.2
   (wiring, D77), M3.3 (watts, D78) and M3.4 (heater, scrubber and waste
   heat, D79) are done; carry on from the roadmap.

Facts you'll need along the way:

- **Next decision number:** D90. Add each new row at the end of the
  table in `docs/scoping/03-decisions.md` (four columns: id, decision,
  why, areas), and update the range in `CONTRIBUTING.md` (D1–D89 now).
- **Save layout version:** 37 (reads only 37) (`SAVE_VERSION` in
  `crates/nighthawk-sim/src/save.rs`). If a change alters what's saved
  (a new field on a content type or on `World`), bump it, update the two
  version tests in `save.rs` (the "version N" asserts and the old-save
  message), then run
  `agent-tools/bless.py -p nighthawk-sim the_save_format_is_stable crates/nighthawk-sim/src/save.rs EXPECTED_SAVE`.
- **Golden hash:** content is part of the state hash, so any content
  change moves `EXPECTED_STATE_HASH` in
  `crates/nighthawk-sim/tests/determinism.rs`. That's expected. If the
  failure message still says 1866 seconds and 74 ambient sounds, the
  scripted game played the same, and you take the new hash from the
  message and say why in the commit. If those numbers change, find out
  why before updating anything.
- **The M2 exit test**, `crates/nighthawk-sim/tests/reachable.rs`,
  proves every craft can be made on the ship from a fresh start. When M3
  adds things to build, extend it so everything buildable is proved
  reachable too.
- **The Claude Docs copy.** The owner reviews the research and scoping
  docs in a commentable copy, *Nighthawk: Research & Scoping*, with one
  tab per file. When a step changes the decision log, the roadmap or the
  README's status, mirror those changes there if your tools can reach
  it, and otherwise say the copy needs updating.

## 2. Where the game stands

The ship is one map, `data/maps/aft_ring.json`, with two decks: the
stasis bay, where you wake, and the crew quarters above it. Below is what
exists that M3 will build on, with where to look.

| System | What it does now | Where |
|---|---|---|
| Structures | Every tile is a structure (bulkhead, deck plating, door, hull breach…) of a material. Its simulation is a few named properties: `walkable`, `leak_cm2`, `climb`, `see_through`, `light`, `interlock_tiles`, `supplies`, `circuit` (D47, D65, D66). | `structure.rs`, `data/structures/` |
| Recipes | The only way a tile changes. An action (`data/actions/`) applied to a structure or furniture turns it `from` one structure `to` another, maybe using items, giving items and needing tool levels: doors opening, cutting, repairs, welding, smashing and dismantling (D43, D46, D55). | `recipe.rs`, `world.rs` (`follow_recipe`), `data/recipes/` |
| Furniture | Its own layer on the floor, with pieces that cover several tiles. Kinds have properties: `walkable`, `blocks_sight`, `holds_ml` (a container), `charges_w`, `revives`, `refills_ml_per_s`, `crafting_speed_percent` (D53, D59, D63, D69, D71). Pieces are placed only by maps; nothing places one in play yet. | `furniture.rs`, `data/furniture/` |
| Circuits | A circuit is only a name. A structure may `supply` one (the emergency generator) or be on one (`circuit`: a light, the power readout). A circuit is fed while something supplying it stands anywhere on the ship: no watts, no wires (D66). `Event::Powered` says when one comes to life. | `world.rs` (`fed_circuits`, `newly_fed`) |
| Power cells | Energy at the item level: cells hold joules, tools and lamps draw watts × seconds, and chargers (furniture with `charges_w`) fill cells put in them (D59). | `power.rs`, `world.rs` (`draw_power`, `run_power`) |
| Air | O₂, N₂ and CO₂ on every tile. Each connected open space evens out every second; hull damage vents to space; pressure doors have a breach interlock, and airlocks cycle (D30, D33, D65, D69). `Survey` sums up each space. | `air.rs`, `space.rs`, `airlock.rs` |
| Heat | Heat on every tile, moving with air and between neighbours, and lost through the outer hull. Nothing produces heat yet. Totals are conserved and tested: heat on board plus heat lost equals the start (D34). | `heat.rs` |
| Body | Breath and warmth meters. Blacking out from either wakes you beside your stasis chamber, which also keeps you breathing and warm while you stand beside it (D33, D34, D63). There's no hunger, thirst or fatigue yet. | `body.rs` |
| Crafting | 25 crafts. Each is known once you've carried every kind of item it uses (since D82: any one of them). Tools and ingredients count from your pockets and from furniture within reach, and a workbench within reach halves craft times (D56, D57, D70–D73). | `craft.rs`, `data/crafts/` |
| The TUI | A map with air and heat overlays (`a`, `t`), a sidebar and a log. Screens that take the map's place: inventory (`i`), crafting (`C`), wear (`W`) and help (`?`). Look (`V`) and interact (`e`) cursors. Keys are tables in `keys.rs` that carry a description of each key, and the help's Keys tab is built from them, so add any new key to a table with its description (D72). | `crates/nighthawk-tui/src/` |

## 3. What M3 must deliver

From the roadmap: **a construction system, a power network solver,
buildables that draw power, and brown-outs.** The exit test: **you can
build a pressurised, powered, heated room from scratch.**

From the MVP's budget and systems in the roadmap:

- **About 10 buildables:** a wall patch, an airlock door, cable, a
  battery bank, a generator, an O₂ scrubber, a heater, a fabricator, a
  workbench and a storage locker.
- **Construction:** place and deconstruct buildables, with a time cost
  and tool qualities.
- **Power:** a network graph of generators, batteries, cables and
  consumers, with brown-outs.
- **Temperature:** heaters.
- **UI:** a power overlay next to the air and heat overlays.

Earlier decisions already point at M3:

- D64 and D66: circuits are names "until M3's power network".
- D71: building your own workbench "waits for M3's construction".
- Research 02, section 3 ("The base must matter"): power should be a
  shared budget that forces trade-offs, and a base that can fail is
  where stories come from.
- Research 02, section 4: power, air and heat can share one per-tile
  grid engine.

## 4. The first proposal (superseded by D74)

**The owner agreed a wider plan on 2026-11-28, recorded as D74:** M3
also brings hunger, thirst, sleep pressure and a hydroponic grow bay,
in nine steps (M3.1–M3.9), and the exit test adds growing, harvesting
and eating food. Follow D74 and the roadmap. The proposal below is kept
for its notes on how each power step might be built.

1. **M3.1: construction.** A build screen (perhaps `B`, a list like the
   crafting screen) of things you can build from content. Choose one,
   then a tile beside you. Building takes time, tools and items, and
   turns that tile into a structure or puts furniture on it: bulkhead
   from metal plates, a door in a frame, a locker, a workbench. Taking
   things down could reuse dismantle. A likely shape is a new content
   folder of constructions, or recipes with a `build` action on floor
   tiles. Either way it's content, not code that knows any particular
   buildable (D43). Extend `tests/reachable.rs` to cover what can be
   built.
2. **M3.2: cables and networks.** Cable as its own layer, as furniture
   is, so a cable can run under a floor or through a bulkhead. A network
   is a connected run of cable. Generators supply watts and consumers
   draw them. The emergency generator, its light and the readout move
   from named circuits (D66) to networks found by connection. Add a
   power overlay.
3. **M3.3: storage and brown-outs.** Each second, supply is set against
   demand on each network. Batteries charge from a surplus and cover a
   shortfall. When a network is short, consumers switch off by priority,
   with a log line, and the sidebar or the readout shows the budget.
4. **M3.4: consumers that matter.** A heater adds heat to the air of its
   tile, and an O₂ scrubber turns CO₂ back into O₂. Both draw watts. Both
   add a source to a system that's tested as conserved, so its
   bookkeeping has to count what was added (see the heat and air
   conservation tests).
5. **M3.5: the exit test.** From a fresh start, build and seal a room,
   wire a generator to a heater and a scrubber, and show the room
   pressurised, powered and warm (at least 10 °C, where warmth stops
   draining). Do it as a test in `tests/` and as a playtest at 80×24 with
   `agent-tools/play.py`.

## 5. Questions for the owner (answered in D74)

- **Hunger, thirst and fatigue.** D14 puts them in the MVP, and the
  budget lists food, but no milestone covers them. Do they belong in M3,
  M4, or a step of their own?
- **Fuel.** The emergency generator runs forever now. Should generators
  need fuel, and where does it come from?
- **What has to be learned first.** Do you know a buildable once you've
  carried its ingredients, as with crafts, or does it need a blueprint
  or a manual found on the ship?
- **Where you can build.** Only beside you? On any floor, or only floor
  in a sealed, pressurised room?
- **Keys.** Which keys for the build screen and the power overlay?
  Check `GAME_KEYS` and the shortcut actions in `data/actions/` for
  clashes: `p` is already Pry open in the interact menu, for example.

## 6. Rough edges left from M2

The owner chose not to fix these in M2:

- Small rooms against the outer hull cool quickly, since heat leaks out
  through the hull (D34). A test workshop of three tiles against the
  hull froze during hours of crafting. Nobody has measured how fast the
  workbench's side room cools with its door shut.
- Taking an emergency light apart leaves its parts on the bulkhead tile
  that replaces it. You can pick them up from beside it, but the log
  says they "fall to the floor".
- Warm clothing waits for M4's cold maintenance deck (D63).
