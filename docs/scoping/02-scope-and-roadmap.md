# Scoping 02: Scope, Pillars and Roadmap

*Drafted 2026-11-26. Assumes Concept C (Nighthawk), see [01-game-concepts.md](01-game-concepts.md).*

## Vision

A turn-based terminal survival game: reclaim a dead starship one sealed room at a time. Every bulkhead opened, cable run and compartment pressurised grows the base and pushes back the frontier. The ship is simulated down to the air in each tile, and it is trying to die.

## Design pillars

1. **The base is a machine.** Air, power, heat simulated; it works because you engineered it and fails when neglected.
2. **Gates are simulation states, not locks** (no air, −80 °C, coolant); you can see why and plan.
3. **Exploration pays in capability:** best loot is a schematic, working machine, or story pointing to the next place.
4. **Legible depth:** a system that matters has an overlay, readout and log line.
5. **Runs everywhere:** single binary, any modern terminal (tmux over SSH first), playable at 80×24.
6. **Time moves only when you do.** No real-time ticking.
7. **The world is 3D:** decks are z-levels; air, heat, creatures and you cross them.

## Non-goals for the MVP

- Multiplayer of any kind (dropped, D3); real-time play
- ~~Graphical tile mode~~ now the browser version (D98)
- Infinite/procedural world (deck layout authored, contents procedural)
- NPC crew / colony management (maybe very late, D6)
- Fluid simulation (atmosphere and temperature first)
- Scripting / modding API (content is data only); audio
- Full body-part injury model (health plus needs)

## MVP: "The First Deck" vertical slice

**Goal:** prove the core loop is fun and the sim readable in about **1–2 hours of play**.

| Content | Target | Examples |
|---|---|---|
| Ship sections | start hab + 3 decks | Stasis bay, crew quarters (vacuum), hydroponics (toxic), maintenance (dark, cold) |
| Materials | ~10 | Hull alloy, steel, copper, polymer, glass, fabric, organics, ceramic, battery chemicals, one exotic |
| Items | ~40 | Tools, suit parts, O2 canisters, cables, patches, food, components |
| Recipes | ~25 | Qualities and material classes, CDDA-style |
| Buildables | ~10 | Wall patch, airlock door, cable, battery bank, generator, O2 scrubber, heater, fabricator, workbench, locker |
| Hazards | 3 | Vacuum, cold, toxic spores |
| Hostiles | 1–2 | Vents; hydroponics |
| Lore | ~15 | Crew logs, terminal entries |

| System | MVP depth |
|---|---|
| Map | Multi-deck grid, chunked, FOV and light radius |
| Atmosphere | Per-tile O2, CO2/toxin, pressure; diffusion; doors seal; breaches vent |
| Temperature | Per tile on the atmosphere grid; heaters; loss to vacuum |
| Power | Graph of generators, batteries, cables, consumers; brown-outs |
| Player body | HP, O2, body heat, hunger, thirst, fatigue |
| Items/crafting | Material-based items, containers with pockets, quality-based recipes, craft from inventory and containers in reach |
| Construction | Place/deconstruct buildables, time cost, tool qualities |
| Turns | Energy/action-cost scheduler, interruptible long actions |
| UI | Map, sidebar, log, inventory, crafting, look mode, overlays (air, power, heat) |
| Saves | Versioned binary, autosave |
| Death | Respawn at stasis pod or base; difficulty decides keep vs drop (D5) |

**Progression arc:**
1. Wake in the stasis bay; the **stasis pod is your lifepod** (D15: trickle of O2 and heat, basic fabricator, respawn). Repair a generator for emergency power; scavenge and craft.
2. **Seal and pressurise** the hab ring (patch breach, airlock, O2 scrubber): the base exists.
3. **Build a fabricator**, craft the first **EVA suit**; opens the vacuum crew quarters on a timer.
4. Find **heater and insulation** schematics there; opens the cold maintenance deck and power junctions.
5. **Reroute power** to hydroponics, handle toxic spores (filters or fire), find the clue to the next sealed deck. End of slice.

**Success criteria:** a new player can always say what to do next; at least one unscripted base failure (breach, fire, brown-out) per normal playthrough, interesting not frustrating; players use overlays unprompted; deterministic (same seed + inputs = same state hash); turns under 5 ms in the reality bubble; playable at 80×24.

## Milestones

Each ends with something playable plus exit criteria. No calendar estimates; re-estimate after M0.

| Milestone | Steps (✅ = done) | Exit criteria |
|---|---|---|
| **M0: Tech spike** ✅ complete | M0.1 `@` walking in one room (sim + tui crates, 3D positions, turn counter moves only on action) ✅; M0.2 room from JSON ✅; M0.3 seeded RNG, determinism test in CI ✅; M0.4 save/load, ahead of decks so everything is saved from the start (D23): M0.4a sim ✅, M0.4b files on disk, save on quit ✅, M0.4c title menu ✅; M0.5 second deck and stairs ✅; ~~M0.6 minimal browser build~~ deferred to M7 (D26) | Runs in tmux over SSH on Debian and natively on macOS; CI tests pass |
| **M1: World and simulation grid** ✅ complete (D26 steps) | M1.1 doors ✅; M1.2 air per tile + overlay ✅, then units (1 m tiles, seconds, action costs) and air evening out per connected space each second ✅ (D29, D30); M1.3 breaches, vacuum, breath (O2) meter ✅ (D33); M1.4 heat per tile, overlay, hull loss, warmth meter ✅ (D34); M1.5 materials (shape + material, hand-set LASER levels) and look mode `V` ✅ (D35); M1.6 interact menu `e`, reach per action ✅ (D36); M1.7 items and repairs: a structures + content folders ✅ (D37), b items, jumpsuit, pockets ✅ (D39), c laser-cutter cutting ✅ (D40), d scrap repair ✅ (D38, D42); then all-content-as-data refactor: R1 one bundle ✅, R2 tool qualities ✅ (D44), R3 actions ✅ (D45), R4b doors as two structures swapped by recipes ✅ (D46, before R4a), R4a structure properties drive physics ✅ (D47), R5 JSON schemas, content how-to, welding proof test ✅ (D48) (D43); M1.8 a FOV and map memory ✅ (D49), b lighting, darkness, hand lamp ✅ (D50); ~~M1.9 100k-turn soak test and performance budget~~ deferred to M6 (D51). Chunking deferred until a map needs it | A breach visibly vents a room ✅; ~~profiled sim in budget; 100k-turn soak~~ moved to M6 (D51) |
| **M2: Items and crafting** ✅ done (D52 steps) | M2.1 furniture layer, multi-tile pieces; stasis chambers, bones, torn padding, bunks/tables/chairs/lockers ✅ (D53); M2.2 lockers as containers, gear locker near wake-up ✅ (D54); M2.3 smash/dismantle furniture, SCREW quality + screwdriver, material tags (only metal scrap patches hull) ✅ (D55); M2.4 crafting screen `C`, first crafts (shiv CUT 1 of scrap material, rags), known once ingredients carried ✅ (D56); M2.5 `p` puts items in containers; craft/repair with items and tools in containers in reach ✅ (D57); (D58) M2.6 power cells for cutter and lamp, lamp switch, charging port in stasis chamber ✅ (D59); M2.7 hand tools with new qualities (hammer, pry bar, wrench) and components (wire, metal plate, cordage, hull patch kit) ✅ (D60); M2.8 clothes (D61): a slots, wear screen `W`, deck shoes, work boots, fabric sling pack ✅ (D61), b `e` examine/act on item, `i` move to another pocket ✅ (D62); M2.9 wake beside stasis chamber after blackout, with gear, from wake/quit box ✅ (D63; warm clothing moved to M4's cold deck); M2.10 generator rescue, first repair problem (D64): a pressure doors with breach interlock, gauges, venting spaces on air overlay ✅ (D65), b circuits, emergency generator, fuse, power readout, stasis-bay encounter with safe route (patch, let air in, fit fuse) ✅ (D66), c emergency rescue suit and O₂ canister for the quick route ✅ (D67), d both routes verified from fresh start + blind playtest at 80×24 ✅ (D68); M2.11 from owner playtest and crafting brainstorm: a cycling airlocks (opening one door shuts its partner first) and stasis chamber refills canisters ✅ (D69), b batch of crafts from reference games, SAW quality (cuts doors like a laser), welding ✅ (D70), c workbench speeds crafts in reach ✅ (D71), d help screen `?` and log line on new crafts ✅ (D72); M2.12 craftable hand lamp and spare O₂ canister (25 crafts total), exit test `tests/reachable.rs`: every craft makeable from a fresh start ✅ (D73) | All ~25 MVP recipes craftable; content-validation test passes ✅ (D73) |
| **M3: Building and power** (D74; food and water moved to M5, D86) | M3.1 construction: build screen `B`, buildables known from ingredients, built on any tile in reach (partition wall, door, airlock door, locker, workbench) ✅ (D75); M3.2 wiring (D76): hidden cable layer in walls/floors, pre-wired with broken runs, laying/taking up cable, networks by connection, switches, power overlay `P`; powered still yes/no ✅ (D77); M3.3 numbers (D76): watts supplied vs drawn per network each second, battery banks, hand-crank generator, brown-outs by priority ✅ (D78); M3.4 heater, O₂ scrubber, waste heat (every watt drawn warms its tile) ✅ (D79); M3.5 sleep pressure, sleep `Z`, actions slow as needs build ✅ (D80); between them, from owner playtest: move-items screen `/`, crafts known from any one ingredient, body heat and character screen `@`, choosing what to make/build from ✅ (D81–D85); M3.6 wall light built into a bulkhead and wired ✅ (D87). Handoff: [04-m3-handoff.md](04-m3-handoff.md) | Build a sealed, powered, heated, lit room from scratch |
| **M4: A bigger, more dangerous ship** (D86) | M4.1 unease: meter builds with dark open tiles in view within ~6 tiles, falls in a lit room, slows you like tiredness ✅ (D88); M4.2 maintenance: powered things wear (faster as worn), tool-only maintain action restores ✅ (D89); M4.3 faster sim skipping settled air and heat (moved from old M5 performance budget, D51): 8 h sleep in ≤5 s on five 64×32 decks, same game bit for bit ✅ (D90: 2.2 s, 20× faster, today's ship 0.38 s; [05-m4.3-plan.md](05-m4.3-plan.md)); M4.4 new ship, hand-built 64×32 decks, mostly tight rooms/corridors with a few atriums, one deck at a time (stasis bay, crew quarters, cold maintenance, dead hydroponics, engineering; settled per deck): M4.4a all five decks drawn at once, dense, as a second ship to play and trim, *the Nighthawk* (`--ship nighthawk`), 34 new furniture, 23 structures, 7 items ✅ (D91). It's the starting ship ✅ (D95). Remaining: playtest and trim it, 1–2 creatures, lore, progression arc, warm clothing and insulation for the cold deck (D63) | Full arc playable start to finish on the new ship; unease and wear make a lit, maintained base worth building |
| **W: The browser** (D98, ahead of the rest of M4) | [07-web-plan.md](07-web-plan.md): W1 shared crate ✅; W2 API, server, desktop and phone pages ✅ (D99); W3 your things ✅ and W4 overlays, character and help ✅ (D100); W5 the terminal on the API; W6 art | Everything but the level editor can be played in a desktop or phone browser |
| **M5: Food and water** (moved from M3, D86; planned D74) | Hunger, food, rations; thirst, water bottles, utility access panels; hydroponic grow tray; real rates throughout | Grow, harvest and eat food in a pressurised, powered, heated room built from scratch |
| **M6: Legibility pass** (was M5, D86) | UI polish: tooltips, contextual help panel, self-explaining log, keymap, colour accessibility; once fun, a 100k-turn soak test (seeded random play: no panics, air and heat conserved, save/load changes nothing) and performance budget (both from M1.9, D51; first speed-up moved to M4.3, D86) | Playtests with 3+ fresh players meet MVP success criteria; soak passes 100k turns; profiled sim in budget |
| **M7: Distribution** (was M6, D86) | cargo-dist release pipeline; browser build (from M0.6) hosted; save compatibility policy | Anyone can download and run it or play in a browser |

### After the MVP (candidate, unordered)

Fluids (flooding, coolant, plumbing); automation (drones, fabricator queues, item transport); more decks and ship-wide mystery; away missions; waking/rescuing crew (DF-style layer); scripting and mods; SSH server mode, possibly shared world.

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Systems depth balloons scope | High | Pillars and non-goals; every system names the gate or loop step it serves |
| Atmosphere sim unreadable in play | High | Overlays and readouts are part of "done"; playtest in M1 |
| Crafting UI tedium (CDDA) | High | Craft from nearby storage, qualities over exact items, batch crafting, remember last recipe |
| Progression feels like a list of keys | Medium | Every gate is a sim state (pillar 2); review content against the gating table |
| Engine work never becomes game | Medium | M0–M4 stay on one playable slice; no general-purpose engine |

## Open questions

All six first-draft questions were answered 2026-11-26; recorded in [03-decisions.md](03-decisions.md):

| # | Question | Decision |
|---|---|---|
| 1 | Concept | Derelict ship (D1) |
| 2 | SSH / multiplayer | Single-player only; Rust (D2, D3) |
| 3 | Tone | Gritty realism; writing can shift mood (D4) |
| 4 | Content format | JSON, schema generated from Rust types (D17) |
| 5 | Death | Respawn at base; difficulty decides keep vs drop (D5) |
| 6 | Crew layer | Not planned; maybe very late (D6) |
