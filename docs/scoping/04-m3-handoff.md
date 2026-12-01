# Handoff: starting M3, building and power

Written at the end of M2 (D73) for a fresh agent starting M3. Source of truth is [AGENTS.md](../../AGENTS.md), [the decision log](03-decisions.md) and [the roadmap](02-scope-and-roadmap.md); where they disagree with this page, they win. M3 is now well under way (M3.1 to M3.6 done, see the roadmap), so §2 describes the game as M2 left it.

## 1. Before you write code

1. Work on the branch your session gives you (an M3 branch `claude/m3-building-and-power` was opened at the M2 PR commit; it only helps if that PR was merged by merge commit or rebase, else start from `master`).
2. Read AGENTS.md fully (architecture rules, gates, agent tools, gotchas) and the decision log; M3 builds on D52–D73, especially D53 furniture, D57 within reach, D59 power cells, D64–D66 generator rescue and circuits, D71 workbench.
3. Run `scripts/check.sh` (at end of M2: 824 tests, ~99.5% line coverage, no function over complexity 10).
4. The plan is D74; M3.1 (D75), M3.2 (D77), M3.3 (D78), M3.4 (D79) were done at time of writing; continue from the roadmap.

**Facts you'll need** (checked against the repo):
- **Next decision number: D95.** Add rows at the end of the `docs/scoping/03-decisions.md` table (four columns: id, decision, why, areas); update the range in `CONTRIBUTING.md` (currently D1–D94).
- **Save version: 39** (reads only 39; `SAVE_VERSION` in `crates/nighthawk-sim/src/save.rs`). If saved layout changes (new field on a content type or `World`): bump it, update the two version tests in `save.rs` ("version N" asserts and old-save message), then `agent-tools/bless.py -p nighthawk-sim the_save_format_is_stable crates/nighthawk-sim/src/save.rs EXPECTED_SAVE`.
- **Golden hash:** content is in the state hash, so content changes move `EXPECTED_STATE_HASH` (`crates/nighthawk-sim/tests/determinism.rs`). If the failure still says 1866 s and 74 ambient sounds, the game played the same: take the new hash and say why in the commit. If those numbers change, find out why first.
- **M2 exit test** `crates/nighthawk-sim/tests/reachable.rs` proves every craft is makeable from a fresh start; extend it so everything buildable is proved reachable.
- **Claude Docs copy** (*Nighthawk: Research & Scoping*, a tab per file): mirror changes to decision log, roadmap and README status if tools reach it; otherwise say it needs updating.

## 2. Where the game stood after M2

One map, `data/maps/aft_ring.json`, two decks: stasis bay (wake) and crew quarters above.

| System | What it does | Where |
|---|---|---|
| Structures | Every tile a structure of a material; simulation = named properties `walkable`, `leak_cm2`, `climb`, `see_through`, `light`, `interlock_tiles`, `supplies`, `circuit` (D47, D65, D66) | `structure.rs`, `data/structures/` |
| Recipes | Only way a tile changes: an action (`data/actions/`) on a structure/furniture turns `from` one structure `to` another, maybe using/giving items, needing tool levels (open, cut, repair, weld, smash, dismantle; D43, D46, D55) | `recipe.rs`, `world.rs` (`follow_recipe`), `data/recipes/` |
| Furniture | Own layer on the floor, multi-tile pieces; properties `walkable`, `blocks_sight`, `holds_ml`, `charges_w`, `revives`, `refills_ml_per_s`, `crafting_speed_percent` (D53, D59, D63, D69, D71). Only maps placed it at the time | `furniture.rs`, `data/furniture/` |
| Circuits | Only a name; a structure may `supply` one or be on one (`circuit`); fed while any supplier stands anywhere on the ship: no watts, no wires (D66). `Event::Powered` | `world.rs` (`fed_circuits`, `newly_fed`) |
| Power cells | Item-level energy: cells hold joules, tools/lamps draw watts × seconds, chargers fill cells (D59) | `power.rs`, `world.rs` (`draw_power`, `run_power`) |
| Air | O₂, N₂, CO₂ per tile; each connected open space evens out each second; hull damage vents; pressure doors with breach interlock; airlocks cycle (D30, D33, D65, D69); `Survey` | `air.rs`, `space.rs`, `airlock.rs` |
| Heat | Per tile, moves with air and between neighbours, lost through outer hull; nothing produced yet; totals conserved and tested (D34) | `heat.rs` |
| Body | Breath and warmth meters; blacking out wakes you beside your stasis chamber, which also keeps you breathing and warm (D33, D34, D63). No hunger/thirst/fatigue yet | `body.rs` |
| Crafting | 25 crafts, known once every kind of ingredient carried (since D82: any one); tools and ingredients from pockets and furniture in reach; workbench in reach halves times (D56, D57, D70–D73) | `craft.rs`, `data/crafts/` |
| TUI | Map with air/heat overlays (`a`, `t`), sidebar, log; screens: inventory `i`, crafting `C`, wear `W`, help `?`; look `V`, interact `e`. Keys are tables in `keys.rs` with descriptions; help's Keys tab is built from them, so add new keys there (D72) | `crates/nighthawk-tui/src/` |

## 3. What M3 had to deliver

Roadmap: **construction system, power network solver, buildables that draw power, brown-outs**; exit test: build a pressurised, powered, heated room from scratch. From the MVP budget: ~10 buildables (wall patch, airlock door, cable, battery bank, generator, O₂ scrubber, heater, fabricator, workbench, locker); place/deconstruct with time cost and tool qualities; power graph with brown-outs; heaters; a power overlay beside air and heat.

Earlier decisions pointing at M3: D64/D66 (circuits are names "until M3's power network"); D71 (own workbench waits for construction); research 02 §3 (power as shared budget forcing trade-offs; a base that can fail makes stories) and §4 (power, air, heat can share one per-tile grid engine).

## 4. First proposal (superseded by D74)

The owner agreed a wider plan on 2026-11-28 (D74): M3 also brings hunger, thirst, sleep pressure and hydroponics in nine steps (M3.1–M3.9), exit test adds growing and eating food (later food and water moved to M5, D86). Follow D74 and the roadmap. The original sketch, kept for build notes:

1. **M3.1 construction:** build screen (`B`, list like crafting); pick a thing, then a tile beside you; takes time, tools, items; turns the tile into a structure or places furniture. Content, not code that knows a buildable (D43). Extend `reachable.rs`.
2. **M3.2 cables and networks:** cable as own layer (like furniture), networks = connected runs; generators supply, consumers draw; the emergency generator, its light and readout move from named circuits to networks; power overlay.
3. **M3.3 storage and brown-outs:** per second supply vs demand per network; batteries cover shortfalls; short networks switch consumers off by priority with a log line; sidebar/readout shows budget.
4. **M3.4 consumers that matter:** heater adds heat to its tile's air; O₂ scrubber turns CO₂ to O₂; both draw watts and must be counted in the conservation tests' bookkeeping.
5. **M3.5 exit test:** from fresh start build and seal a room, wire a generator to heater and scrubber, show it pressurised, powered, warm (≥10 °C, where warmth stops draining); as a `tests/` test and an 80×24 playtest with `agent-tools/play.py`.

## 5. Questions for the owner (all answered in D74)

Hunger/thirst/fatigue home (M3, M4 or own step); whether generators need fuel; whether buildables are learned from ingredients like crafts or need blueprints; where you can build (beside you, any floor, or sealed rooms only); keys for build screen and power overlay (check `GAME_KEYS` and `data/actions/` shortcuts; `p` is already Pry open).

## 6. Rough edges left from M2 (owner chose not to fix)

- Small rooms against the outer hull cool fast (D34); a 3-tile test workshop froze during hours of crafting; the workbench's side room with door shut was never measured.
- Taking an emergency light apart leaves its parts on the replacing bulkhead tile (pick up from beside it), but the log says they "fall to the floor".
- Warm clothing waits for M4's cold maintenance deck (D63).
