# Research 02: The Progression Loop

*Researched 2026-11-26.* How the Subnautica / Abiotic Factor / Minecraft loop works mechanically, and what changes in a deep simulation drawn in a terminal.

## 1. The loop

**EXPLORE** (new area) → **FIND** (materials, blueprints, knowledge) → **CRAFT / BUILD** (items, tools, base modules, infrastructure) → **CAPABILITY** (survive longer, reach further, process more) → back to Explore.

| Step | Player's question | What must be true |
|---|---|---|
| Explore | "What's over there?" | Next area seen or hinted before reachable (signal, sealed door, deeper level) |
| Find | "What did I get?" | Loot includes *knowledge* (blueprints, schematics, logs), not just materials; rare finds feel rare |
| Craft / Build | "What can I make now?" | New recipes open visible *new options*, not +5% stats |
| Capability | "Where can I go now?" | It is the key to the area seen but unreachable. **This closes the loop** |

If capability doesn't open a new place or way of acting, the loop is a grind; most failed survival-crafting games break here.

## 2. Gating (most systemic to most arbitrary)

| Gate type | Example | Systemic? | Notes |
|---|---|---|---|
| **Environmental envelope** | O2, pressure/depth, cold, heat, radiation, toxic air, dark | ★★★ | Best: a *soft* gate (can enter, can't stay), falls out of the simulation |
| **Logistics / range** | Carry weight, travel time, battery, outposts | ★★★ | Reason for forward bases and vehicles |
| **Infrastructure** | "Fabricator needs 5 kW", "reactor needs coolant" | ★★☆ | The base itself is the gate; fits "base is a machine" |
| **Tool / material tier** | Can't cut hull plate without a plasma cutter | ★★☆ | Readable, but a list of keys unless tiers have physical reasons (hardness, melting points) |
| **Knowledge** | Need blueprint, or scan/research | ★☆☆ | Good as *loot*, not as the only gate ("haven't read the book" feels arbitrary) |
| **Access keys** | Keycards, codes, story flags | ☆☆☆ | Sparingly, as narrative punctuation (Abiotic Factor mixes them with environmental gates) |

**Principle:** every important gate is a simulation state, not a flag. A vacuum deck is closed because it has no air; seal the breach and pump atmosphere in and it opens.

## 3. The base must matter

Weak survival games: base = decoration plus storage. Good ones: **mechanically necessary** and **a place of risk**. A base should provide:
1. **Life support:** the only place the environment is survivable long; defines the safe area.
2. **Processing:** raw to useful (smelting, refining, chemistry) at physical stations with power and inputs.
3. **Storage and logistics:** holds what you can't carry; later moves items itself.
4. **Power:** generates and distributes; a shared budget forcing trade-offs.
5. **Restoration:** medical care, rest, repair, recharging.
6. **Projection:** reach via vehicles, beacons, outposts, drones.
7. **It can fail:** breaches, fires, power loss, contamination, intruders; a living machine needing maintenance. *This is where emergent stories come from*, and what separates ONI and DF from a menu with walls.

## 4. Which simulation layers give the most depth

Ranking by loop value against cost:

| System | Loop value | Cost | Terminal read | Recommendation |
|---|---|---|---|---|
| **Materials with properties** (hardness, conductivity, melting point, flammability, density) | Very high: tiers, crafting, fire, damage | Medium | Yes (info, colours) | **Core, day one** |
| **Atmosphere per tile** (O2, CO2/toxins, pressure) | Very high: gating, breaches, expansion | Medium-high | Yes (overlay, tint) | **Core** |
| **Power network** | High: infrastructure gating, trade-offs | Medium | Yes (overlay, cable glyphs) | **Core** |
| **Temperature per tile** | High: cold/heat zones, fire, cryo, reactors | Medium (shares atmosphere grid code) | Yes (overlay) | **Core-lite**, with atmosphere |
| **Fluids** (water, coolant, fuel) | Medium-high: flooding, plumbing | High | Yes, tricky | Phase 2 |
| **Body / health** | Medium: survival tension | Low (needs) to high (body parts) | Yes | **Needs early, body parts later** |
| **Lighting / visibility** | High for atmosphere and dread | Low-medium | Very good | **Core** |
| **Sound / noise** | Medium: stealth, creature behaviour | Medium | Yes (log, indicators) | Phase 2 |
| **Ecology / creature AI with needs** | Medium-high: living world | High | Yes | Phase 2–3 |
| **Automation / logistics** | Very high late | High | Yes | Phase 3 |
| **NPC crew / colony management** | High, changes the genre | Very high | Yes (DF) | Phase 3+, or never |
| **Life support: water and waste** | High: closes ONI-style loop | Medium (items) to high (plumbing) | Yes | **Water in MVP, waste right after** (D14) |
| **Radiation** (sources, shielding by material, dose) | High: gates reactor deck | Medium (shares grid code) | Yes (overlay, dosimeter) | **Right after MVP** |

Rule: **pick systems that share infrastructure.** Atmosphere, temperature, fluids and power can use one dense per-tile grid and flow solver: one engine supports four systems.

## 5. Pacing: the first hour

Model: Subnautica's first 30 minutes (safe shallows, lifepod, fabricator, first scans, a glimpse of deeper).

| Time | Beat |
|---|---|
| 0–5 min | Wake; learn move, look, pick up; one immediate need (falling O2 or cold) |
| 5–15 min | Scavenge start area; craft a first tool; fix one thing (emergency power); base "turns on" |
| 15–30 min | First trip into hostile territory with a hard limit (O2 or temperature); return with something new |
| 30–60 min | Build first real station; extend safe area by sealing and pressurising a room; see the next gate (sealed bulkhead, irradiated deck, signal) |

**Test:** at every point in the first hour a new player can say aloud what they are trying to do next.

## 6. Terminal-specific constraints

| Constraint | Implication | Mitigation |
|---|---|---|
| One cell per thing, 1–2 glyphs of vocabulary | Readable from glyph, colour and context alone | Strict glyph/colour language; look/inspect mode; overlays (atmosphere, power, temperature) |
| No ambient audio/visuals for dread | Tension from information | Sensor pings, warning logs, narrowing light radius, countdowns, unreliable readouts |
| Text is cheap, images aren't | Lore and descriptions carry tone | Invest in writing: flavour text, logs, in-world terminals |
| Menus get tedious | Crafting/inventory UI decides fun | Cogmind-level polish: filtered lists, crafting from containers in reach, batch actions, sensible defaults |
| Turn-based input | Tactical, not action | Expressive turn system: time costs, interruptions, "wait until healed or something appears" |

## 7. Anti-patterns

- **Grinding for counts** ("collect 40 copper"): make material *quality and kind* matter more than quantity.
- **Recipe-book bloat:** fewer recipes with flexible inputs (qualities, material classes).
- **Inventory paperwork:** bad UI is the problem, not logistics. Logistics stays a problem the player solves (D12): early crafting uses what's on you and in containers in reach; networked storage and transport are machines built later (as in Applied Energistics 2, Mekanism). Meaningful containers (a medical pouch that survives dropping your pack), smooth UI for moving things.
- **Gates with no reason:** if players can't explain why they can't go somewhere, the gate is bad.
- **Safe at home forever:** the base needs upkeep and the next important resource is out there.
- **Hidden depth:** a system that matters gets an overlay, readout and log line.

## Sources

General design analysis; game facts in [01-genre-landscape.md](01-genre-landscape.md). CDDA tool qualities and recipes: [JSON_INFO](https://docs.cataclysmdda.org/JSON_INFO.html) · [recipe JSON](https://srgnis.github.io/cdda-wiki/cdda_wiki/Recipe_JSON_Info.html). Abiotic Factor sectors and benches: [GamingTrend roadmap](https://gamingtrend.com/news/abiotic-factor-got-an-updated-roadmap-for-2026/).
