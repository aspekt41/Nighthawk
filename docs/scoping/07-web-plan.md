# Playing in the browser (proposed)

*Drafted 2026-12-21. A plan, not a decision: nothing here is built. The choices under [What needs the owner](#what-needs-the-owner) become `D<n>` rows in [03-decisions.md](03-decisions.md) once agreed.*

## Goal

Run one command, open `localhost` in a browser, and play the same game with graphics. The terminal version stays. The square grid stays: it's in movement, sight, air, heat and every map.

The bigger aim is **being able to tell what's going on and what you can do**, where the terminal (and Cataclysm: DDA) is weakest:

- **Hover** over a tile to see what it is, what it's made of, what's lying there, and its air and power.
- **Click** a tile to list everything you can do to it, with time and materials. What you can't do yet stays listed, with the reason ("needs a screwdriver").
- **Always on screen:** breath, warmth, tiredness, unease and suit air as bars, and what's within reach.

## What we have to build on

| Already there | So the browser gets it cheaply |
|---|---|
| The sim has no terminal code (D18); `World::apply` is the only way in | No rule changes, no save change, golden hash untouched |
| `options_at` lists a tile's actions, each with what blocks it | The click menu, almost ready-made |
| The sim knows ids, not looks (D94) | A second tile set beside `data/tui/tiles.json` |
| `is_visible`, `remembered` | Fog of war |

| In the way | Size |
|---|---|
| Wording, saves, data loading and the move-items and choose-ingredients logic live inside `nighthawk-tui` | `text.rs` and `saves.rs` don't use ratatui; `haul.rs` and `choose.rs` mix logic with drawing |
| Panels in `ui.rs` build facts and terminal lines together | About 2,200 lines before its tests. Move out only the facts the browser needs, step by step |
| `App` is driven by terminal key events | The browser keeps its own "which panel is open" state, so `App` stays as it is |
| `Command` can't be read from JSON yet | Small: add serde to it and the types inside it |

Measured on the Nighthawk (release build, cloud container): a one-turn wait takes about 0.5 ms; writing the save as text takes 3.5 ms, for 3 MB. Speed isn't a constraint.

## Design

```text
 browser (canvas map, HTML panels)
    │  POST /api/command        ▲  scene + new log lines, as JSON
    ▼                           │
 nighthawk-web (local server) ──┴─▶ World::apply ─▶ nighthawk-sim
        └──── nighthawk-front (words, saves, data loading) ◀── nighthawk-tui
```

**A shared crate, `nighthawk-front`,** holds what both front-ends need. Otherwise every message is written twice and drifts apart.

**A new crate, `nighthawk-web`:** `cargo run -p nighthawk-web`, with `--port`, `--ship` and `--seed`. It prints the address to open. The page's files are built into the program, so it's still one binary.

**Plain HTTP requests, not a WebSocket.** A WebSocket is for a server that speaks unprompted. Here time moves only when you act (D7), so every update answers a request. Requests are simpler, easier to test, and recover from a dropped connection by themselves. A WebSocket can be added later if something needs one.

**The server sends a *scene*:** only what your character can see or remembers, plus status, log and options. Unseen rooms never reach the browser. The browser decides no rules; it draws the scene and sends commands.

**Drawing:** the map on a `<canvas>`, panels in ordinary HTML. A deck is 64 × 32 tiles, small enough that no game engine or graphics library is needed. Plain JavaScript modules, no `npm` build step.

**Art:** SVG, one file per kind of thing, listed by content id in `data/web/tiles.json`. There are 44 structures, 45 kinds of furniture, 42 items and 4 cables: 135 pictures at most. Until a thing has a picture it's drawn as its terminal glyph and colour, so the game is playable from the first step and art arrives gradually. Walls, floors, doors and light do most of the work and come first. [game-icons.net](https://game-icons.net/about.html) (CC BY 3.0, credit the authors) could cover many items; the ship itself should be drawn for this game.

**Libraries** (versions checked 2026-12-21): `axum` 0.8.9 on `tokio` 1.55.0. `tiny_http` is simpler, but its last release was in 2022, which fails our "maintained crates" rule.

**Safety:** it listens only on `127.0.0.1`. It refuses requests whose `Host` or `Origin` isn't its own address, because otherwise any website open in the same browser could try to send it commands.

**Playing from another machine:** if the game runs on the Debian box and the browser is on the Mac (D16), `localhost` means the Mac. An SSH tunnel fixes it: `ssh -L 8080:localhost:8080 <the-box>`. The server prints this hint at startup.

**Saves:** the same file as the terminal version, so you can switch between them. A closed tab can't be relied on to say goodbye, so the server saves shortly after you act and on exit. Running both at once would let one overwrite the other's save, so a lock file makes the second refuse to start a game.

## Steps

Each ends playable, passes `scripts/check.sh`, and changes no rules.

| Step | What | Done when |
|---|---|---|
| **W1: Shared crate** | Move words, saves and data loading to `nighthawk-front`; split logic from drawing in `haul.rs` and `choose.rs` | Every terminal screen byte-identical |
| **W2: Walk around** | Server, scene, canvas map with glyph tiles and first wall, floor and door art; fog and light; status bars; log; move, wait, climb; saving | You can explore the Nighthawk in the browser |
| **W3: See and do** | Hover card; click menu with reasons; "within reach" panel | Every action on a tile works by mouse or key. **Stop here for a playtest** |
| **W4: Your things** | Inventory, moving items by drag or click, wearing, crafting, building with a preview on the map | The new-players guide can be finished in the browser |
| **W5: The rest** | Air, heat and power overlays; character, sleep, blackout, title menu, help | Nothing needs the terminal except the level editor |
| **W6: Art** | Pictures for everything else; state shown on the tile (powered, broken, venting) | No glyphs left on the Nighthawk |

**Tests:** scene building and the server are Rust, under the existing gates. The JavaScript stays thin, and a small Playwright script in `agent-tools/` (the browser's `play.py`) opens the page, plays keys and takes a screenshot.

**Not in this plan:** hexes, a browser level editor, sound, animation beyond simple movement, click-to-walk (worth considering after W3), and hosting it for others. That last one is M7; it would compile the sim to WebAssembly and could reuse this page.

## Risks

| Risk | Answer |
|---|---|
| Two front-ends double the work of each new feature | Shared words and facts (W1); the sim keeps answering "can I, and why not?" |
| Art swallows the project | Glyph fallback; art is last and one picture at a time |
| The page starts deciding rules | It gets options and reasons from the server, never works them out |

## What needs the owner

1. **Roadmap.** Graphical tiles are listed as a non-goal for the MVP, and the browser build sits in M7 (D26). This plan moves a local browser version ahead of the rest of M4. *Suggested: do it now, as its own milestone.*
2. **The terminal version.** *Suggested: keep it working, and require new features in both once W5 is done.*
3. **Art style,** needed by W2 for walls and floors. *Suggested: flat, top-down line art, dark with a few strong colours, so light and warnings stand out.*
