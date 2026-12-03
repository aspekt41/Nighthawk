# Scoping 01: Game Concepts

*Drafted 2026-11-26. Four original premises in the explore/craft/build genre, judged against the research: a closed **explore → find → craft → capability** loop, **gates from the simulation**, a **base that is a machine**, and **terminal legibility**.*

Shared by all concepts:
- **Avatar game, not colony manager** (Subnautica, Abiotic Factor, Minecraft, CDDA control model). DF-style management of agents (drones, rescued crew) may come later as an optional layer.
- **Turn-based with action costs**: suits deep simulation, determinism, SSH and browser play.

## The concepts

| | Premise | Gating | Terminal fit | Risk |
|---|---|---|---|---|
| **A: Undertow** | Flooded ocean research colony; descend through habitats | Depth, pressure, O2, dark, cold | ★★☆ (open water is empty grid; dread is audiovisual) | Measured against Subnautica 2 (Early Access May 2026) |
| **B: Sublevel** | Containment-breach underground facility, many sectors | Power, keycards, toxic gas, radiation, entities | ★★★ | Close to Abiotic Factor / Half-Life / SCP; little outdoors |
| **C: Nighthawk** ⭐ | Wake from stasis on a dark derelict starship; reclaim it | All from the simulation (below) | ★★★ (decks = z-levels; overlays read as ship-computer screens) | Atmosphere and power sim is the hardest engineering; MVP must prove it early |
| **D: Frontier** | Procedural wilderness planet, Minecraft/CDDA loop | Material tiers, depth, climate | ★★☆ (noisy terrain; needs infinite-world machinery) | Largest scope; weakest directed progression (CDDA's flaw) |

### Concept C: Nighthawk (chosen)

You wake from emergency stasis on the **Nighthawk**, a vast long-haul vessel drifting dark for an unknown time, mostly airless, frozen, flooded, overgrown or irradiated. The ship is the world; taking it back is the game.

- **Loop:** explore a deck (each a "biome" defined by *how it failed*) → find salvage, schematics, crew logs, intact machines → craft and build (tools, suit upgrades, patches, cables, pumps, generators, fabricators) → capability: reseal, re-pressurise, re-power. **The base grows into the ship**; the safe area stages the next deck.
- **Gating (all simulation):**

  | Section state | Why blocked | What opens it |
  |---|---|---|
  | Vacuum / breached | No air, O2 runs out | EVA suit and tanks; later patch and pressurise |
  | Cryo / frozen | Heat drain | Insulated suit, heaters, restored heating loop |
  | Flooded | Drowning, currents, electrical hazard | Pumps, rebreather, isolate power |
  | Overgrown hydroponics | Toxic spores, hostile flora/fauna | Filters, fire, herbicide chemistry |
  | Reactor / engineering | Radiation, heat, high voltage | Shielding, dosimetry, insulated tools |
  | Locked command decks | Security, power required | Power routing, rebuilt access systems |
- **Base is a machine:** per-tile atmosphere (doors, seals, breaches); a real power network (cables, breakers, batteries, loads); heat and cooling. Reclaimed rooms must be *maintained*; breaches, fires, brown-outs and things in the ducts make the stories.
- **Materials (DF lesson):** hull alloy, polymers, glass, organics, exotics, each with hardness, conductivity, melting point, flammability, radiation shielding. Tiers come from physics (hard, high-melting hull alloy needs a plasma cutter).
- **Mystery:** crew logs and terminals tell what happened (why the ship went dark); signals and sealed doors mark the next places.
- **Post-MVP layers:** automation (cargo drones, fabricator queues), waking or rescuing crew (optional DF-style layer), propulsion and navigation, **away missions** (asteroids, wrecks, planets; Abiotic Factor's portal worlds as pattern).
- **Scope control:** finite, hand-shaped world with procedural detail: deck layouts from authored room/module templates (CDDA map pieces), authored deck graph.
- **Risks:** space derelicts are familiar (System Shock, Dead Space, Barotrauma, FTL) but none is this game.

## Comparison

Scores 1 (weak) to 5 (strong); scope risk inverted (5 = most manageable).

| Criterion | A | B | **C** | D |
|---|---|---|---|---|
| Fits explore/find/craft/base loop | 5 | 4 | **5** | 4 |
| Gates from the simulation | 4 | 3 | **5** | 3 |
| "Base is a machine" depth | 3 | 3 | **5** | 3 |
| Terminal fit and legibility | 2 | 5 | **5** | 3 |
| Distinct from inspirations | 2 | 2 | **4** | 2 |
| Scope manageability | 3 | 4 | **4** | 1 |
| Room to grow | 3 | 3 | **5** | 5 |
| **Total** | 22 | 24 | **33** | 21 |

## Recommendation

**Decided (D1): Concept C**, see [03-decisions.md](03-decisions.md). It is the only concept where what you build and what you explore are the same object (base expansion = world progression = reclaiming the ship), and the terminal is part of the fiction (you read the ship's systems). B's sector gating and dense interiors are already in C; D's open exploration can return as **away missions**.

**Variant considered, not chosen:** the Nighthawk has crash-landed; the wreck is the base and the planet surface and caves are the exploration space. Gives up C's purity for outdoor variety. See [open questions](02-scope-and-roadmap.md#open-questions).
