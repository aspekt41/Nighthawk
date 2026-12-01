# Research 01: Genre Landscape

*Researched 2026-11-26.* Two lineages meet in Nighthawk: **terminal/ASCII simulation games** (depth of systems, plain UI) and **explore → gather → craft → build survival** (a loop where your base makes you more capable). For each game: what to steal, what to avoid.

## 1. Terminal / simulation lineage

### Dwarf Fortress (Bay 12; Steam edition by Kitfox)
2026 state: active 20+ years; 1M+ Steam copies (Apr 2025); Siege and dinosaur updates; "Myth & Magic" (procedural magic) announced for late 2026; classic 53.14 (May 2026), 53.16 reported Aug 2026.
- **Steal:** materials as data with physical properties (density, melting/boiling points, fracture strength) that combat, construction, fire and magma all read (most important lesson); raws (plain-text data files enable modding); z-levels and fluids (digging down as progression, unscripted hazards); emergent narrative from logs.
- **Avoid:** illegibility (UI was its barrier for 15 years; the Steam edition sold partly for readability); unbounded scope (Nighthawk needs a finishable core).

### Cataclysm: Dark Days Ahead (CleverRaven, open source)
2026 state: stable 0.H "Herbert"; 0.I candidate branch mid-2025; experimental builds through Aug 2026; Bright Nights fork releases through 2026. Closest game to "terminal Subnautica" (one avatar, needs, looting, crafting, building, vehicles as mobile bases).
- **Steal:** crafting by tool *qualities* (`CUT 1`, `HAMMER 2`, any item with the quality works; content grows combinatorially without authoring each combination); turn-based with time-costed actions (deep simulation, deterministic, latency-proof for SSH and browser); everything in JSON (`data/json`, mods in `data/mods` with `modinfo.json`; adding content needs no C++); the "reality bubble" (full fidelity near the player, cheap or lazy elsewhere); vehicles as bases.
- **Avoid:** inventory and crafting tedium ("which pocket is it in"); content bloat of near-duplicates; weak authored progression (sandbox drift once fed and housed).

### Caves of Qud (Freehold; Kitfox)
1.0 Dec 2024; Switch Feb 2026; **Diaspora** expansion Early Access Dec 9, 2026.
- **Steal:** everything is an object made of attachable parts talking through events (door, gun, creature and wall share machinery, so interactions come nearly free); strong tone and prose (descriptions do the art direction's job); a curated glyph-and-colour palette (ASCII can look good).

### Cogmind (Grid Sage Games)
- **Steal:** best UI in the genre (information hierarchy, contextual highlighting, generous feedback); "you are your inventory" (a short, legible crafting loop with trade-offs; relevant to suit and tool modding).

### Other terminal survival
Thin field: *Robinson* and small itch.io projects; 2026 "ASCII" hits (*ASCII Survivors*, May 2026) are action games using text as art style.

> **Opportunity:** no terminal game combines Subnautica-style *authored, gated progression* with DF/CDDA-style *systemic depth*. CDDA has depth without the directed loop; Subnautica and Abiotic Factor have the loop without the depth. That gap is Nighthawk's reason to exist.

## 2. Explore → craft → build lineage

### Subnautica and Subnautica 2 (Unknown Worlds)
Subnautica 2 entered Early Access **May 14, 2026** (Steam, Epic, Xbox/Game Pass) after a delay and a public leadership dispute with Krafton; EA expected 2–3 years.
- **Steal:** the environment is the gate (depth = danger, pressure, dark, O2 cost; progression extends your survivable envelope); knowledge as loot (scanned fragments unlock blueprints; exploration pays in capability); the base is life support (O2, storage, fabrication, power, recharge; expanding toward danger is a choice); a gradient of biomes with a visible but unreachable "next place" and breadcrumbs (signals, wrecks, logs).
- **Translation risk:** much of its power is audiovisual; in a grid, dread must come from systems and information (sensor pings, failing O2 counter, warnings, glyphs half-seen at the edge of light).

### Abiotic Factor (Deep Field)
1.0 July 2025; spring 2026 "Cosmic Companions" added chemistry and distillation (pets planned); roadmap to 2027 (quests, tree farming, official mods, paid DLC "Entropic Break").
- **Steal:** a facility of sectors, each with hazards and themes, opened by keycards, power, environmental gear or story (suits grid-and-rooms *perfectly*); benches as progression nodes (new bench = visible milestone); mundane things repurposed (office chairs and vending machines become gear; salvage is funny and plausible); excursion worlds via portals for exotic resources (self-contained biomes).

### Minecraft
- **Steal:** legible material tiers (wood, stone, iron, diamond; each tier a tool unlocking the next); dig down (vertical progression, deeper = rarer and more dangerous; maps onto terminal z-levels); automation as late game ("I craft things" becomes "I build machines that craft things").

### RimWorld (Ludeon) and Oxygen Not Included (Klei)
Colony sims, relevant for base depth.
- **RimWorld:** a *storyteller* AI paces threats (tension and release, not a fixed curve); Odyssey DLC (July 2025) was its biggest expansion by revenue, so the audience is healthy.
- **ONI:** clearest "the base is a machine": gases, liquids, temperature simulated per tile; the base is plumbing, power and atmosphere problems. Closest to Nighthawk's systems ambitions.

## 3. Synthesis

| Source | Borrow | Leave behind |
|---|---|---|
| Dwarf Fortress | Material properties drive everything; data-file content; z-levels; fluids | Illegible UI; infinite scope |
| CDDA | Tool qualities; time-costed turns; JSON content; reality bubble; mobile bases | Inventory tedium; item bloat; no directed progression |
| Caves of Qud | Parts plus events; strong writing; deliberate colour | |
| Cogmind | UI clarity and feedback as core feature | |
| Subnautica | Environmental gating; knowledge-as-loot; base as life support; visible "next place" | Reliance on audiovisual dread |
| Abiotic Factor | Sector-gated facility; benches as milestones; salvage humour; excursions | |
| Minecraft | Tiered materials; dig down; automation late game | Infinite world |
| ONI / RimWorld | Base as simulated machine; storyteller pacing | Full colony management (later, maybe) |

**Takeaway:** Subnautica's loop, ONI's base, CDDA's interface model, DF's material simulation, made readable the way Cogmind is.

## Sources

- Dwarf Fortress: [Bay 12 Games](https://www.bay12games.com/dwarves/) · [PC Gamer: 1M on Steam](https://www.pcgamer.com/games/sim/dwarf-fortress-sells-1-million-copies-on-steam-so-now-bay-12-games-can-afford-that-little-party-it-planned) · [PC Gamer: Myth & Magic update](https://www.pcgamer.com/games/sim/holy-crap-its-happening-dwarf-fortress-gets-its-first-myth-and-magic-update-later-this-year-bringing-each-players-world-its-own-procedural-magic-system/) · [PCGamesN: Dino update](https://www.pcgamesn.com/dwarf-fortress/dino-update) · [GameNGuide: Myth & Magic](https://www.gamenguide.com/articles/108900/20260828/dwarf-fortress-myth-magic-update-adds-procedural-sorcery-enchantments-magical-research.htm) · [Kotaku: Siege update](https://kotaku.com/games/dwarf-fortress-siege-update)
- Cataclysm: DDA: [Releases](https://cataclysmdda.org/releases) · [GitHub releases](https://github.com/CleverRaven/Cataclysm-DDA/releases) · [JSON_INFO](https://docs.cataclysmdda.org/JSON_INFO.html) · [Modding guide](https://docs.cataclysmdda.org/MODDING.html) · [Bright Nights releases](https://newreleases.io/project/github/cataclysmbn/Cataclysm-BN/release/2026-06-14)
- Caves of Qud: [RPGamer: Diaspora announced](https://rpgamer.com/2026/10/caves-of-qud-diaspora-expansion-announced/) · [Nintendo Life: Switch release](https://nintendolife.com/news/2025/11/15-years-in-the-making-caves-of-qud-is-finally-coming-to-nintendo-switch) · [Wiki changelog](https://wiki.cavesofqud.com/wiki/Changelog)
- Subnautica 2: [Unknown Worlds: EA released](https://unknownworlds.com/news/subnautica-2-early-access-released) · [Gematsu: May 14 launch](https://www.gematsu.com/2026/04/subnautica-2-launches-in-early-access-on-may-14) · [GamesRadar](https://www.gamesradar.com/games/survival/subnautica-2-launches-may-14-in-early-access-on-steam-epic-and-xbox-with-krafton-not-listed-as-publisher-after-all-that-legal-drama/)
- Abiotic Factor: [GamingTrend: 2026 roadmap](https://gamingtrend.com/news/abiotic-factor-got-an-updated-roadmap-for-2026/) · [GamingTrend: Cosmic Companions](https://gamingtrend.com/abiotic-factor/the-cosmic-companions-update-is-coming-to-abiotic-factor-this-spring) · [foro3d: roadmap to 2027](https://foro3d.com/en/2026/octubre/abiotic-factor-confirma-su-hoja-de-ruta-hasta-2027-con-mods-y-dlc.html)
- RimWorld: [GameDiscoverCo: Odyssey performance](https://newsletter.gamediscover.co/p/how-rimworlds-latest-dlc-was-its) · [ComicBook: Odyssey Steam charts](https://comicbook.com/gaming/news/rimworld-steam-charts-odyssey-dlc-basically-rimworld-2)
- Terminal survival games: [itch.io ascii + survival](https://itch.io/games/tag-ascii/tag-survival) · [Game Rant: ASCII roguelikes](https://gamerant.com/best-roguelikes-ascii-art/) · [ASCII Survivors (Steam)](https://store.steampowered.com/app/4588220/ASCII_Survivors/)
