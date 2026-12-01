# Research 03: Technology for a Terminal Simulation Game

*Researched 2026-11-26; versions checked against crates.io, PyPI and the Go module proxy that day.*

## 1. Requirements

| # | Requirement | Why |
|---|---|---|
| R1 | **Runs everywhere:** primary Debian in tmux over SSH from macOS (D16); native Linux/macOS; Windows best-effort; browser later | Core appeal |
| R2 | **Sim performance:** per-tile atmosphere, temperature, power over tens of thousands of tiles plus hundreds to thousands of entities | Depth is the game |
| R3 | **Determinism:** same seed + inputs = same world | Debugging, replays, saves, tests |
| R4 | **Data-driven content** (items, materials, recipes, map pieces) | Content scales; modding (CDDA, DF) |
| R5 | **Fast iteration** for one or few developers | Actually ship |
| R6 | **Long-lived codebase** | Such games grow for years |
| R7 | **Single binary**, no runtime | "It just runs" |

## 2. Language and framework options

| Option | Version (Nov 2026) | Strengths | Weaknesses | Verdict |
|---|---|---|---|---|
| **Rust + Ratatui + Crossterm** | ratatui **0.30.2** (Jun 2026), crossterm **0.29.0** | Native speed, no GC; static binary; crossterm on Windows/macOS/Linux; ratatui leading Rust TUI (0.30 modularised crates, `no_std`); strong ECS/serde/procgen/pathfinding ecosystem; WASM via **Ratzilla 0.3.1**; SSH via **russh 0.65** | Slower iteration than Go/Python; learning curve; compile times | ✅ **Recommended (chosen, D2)** |
| **Go + Bubble Tea v2 + Wish** | bubbletea **v2.1.3** (25 Nov 2026); v2 Feb 2026 ("Cursed Renderer") | Fast iteration; **Wish makes any Bubble Tea app an SSH server** (turnkey SSH multiplayer: snakes.run, SSHTron); single binary | Elm-style architecture suits UI more than a heavy sim; GC pauses (fine turn-based); thinner game ecosystem | 🥈 Runner-up; not pursued (multiplayer dropped, D3) |
| C++ (ncurses/FTXUI) | n/a | DF/CDDA lineage, control, speed | Build systems, portability, memory safety, slow solo iteration | ❌ |
| Python + Textual | textual **8.2.8** | Fastest UI prototyping, nice widgets | Too slow for per-tile sim; runtime distribution awkward | ❌ game; ✅ quick content/debug tools |
| C# / .NET (Terminal.Gui) | n/a | Good language and tooling | Heavy runtime; SadConsole is graphical | ❌ |
| Zig / Odin | n/a | Fast, simple | Immature TUI/game ecosystems | ❌ for now |

**Why Rust:** R2, R3, R7 favour compiled, no-GC, memory-layout control (dense per-tile grids are the core workload). The **sim core is a pure library crate** compiling to native and `wasm32`, with terminal, browser (Ratzilla) and SSH (russh) front-ends on top. Ratatui has momentum (2025–26 terminal roguelikes like *Crawlfest* use ratatui 0.30 + crossterm 0.29); roguelike-specific libraries are unmaintained (§4).

*Reconsider Go only if a shared SSH world became the main attraction. Resolved: Rust (D2), multiplayer dropped (D3); see [Open Questions](../scoping/02-scope-and-roadmap.md#open-questions).*

## 3. Recommended architecture

`nighthawk-sim` (library crate, no I/O, deterministic): dense chunked world grid per layer (tile ids, atmosphere O2/CO2/pressure, temperature, power network graph, light/visibility); entities (ECS): actors, items, machines, projectiles; systems (needs, AI, crafting, construction, flow solvers); content DB loaded from data files; action-time/energy turn scheduler; seeded RNG streams. Front-ends take commands in and read state/events out: `nighthawk-tui` (ratatui + crossterm), `nighthawk-web` (ratzilla wasm, later), `nighthawk-ssh` (russh + tui, later/maybe).

Key decisions:
1. **Sim/UI separation is non-negotiable.** Sim takes `Command`s, emits `Event`s and state, never touches the terminal: headless tests, multiple front-ends, replays. Plain serialisable data lets a web front-end stream them (D18).
2. **Turn-based with action costs** (energy scheduler, CDDA move points). Time moves only when the player acts (D7); environmental systems simulate exactly the time each action costs, never wall-clock; long actions advance many ticks.
3. **Grid data not in the ECS:** dense struct-of-arrays per chunk, 3D from day one (D8) (e.g. 32×32 chunk, one `Vec<f32>` per gas); flow solvers are tight loops over contiguous memory; ECS holds *things*.
4. **Reality bubble plus lazy catch-up:** full fidelity near the player; distant chunks frozen and caught up approximately on load, or low frequency; bounded cost at any world size.
5. **Deterministic RNG:** seeded PCG (`rand_pcg` **0.10.3**), separate streams per subsystem so a new roll doesn't change other outcomes; only the raw generator is used, range/choice helpers are ours so library upgrades can't change outcomes (D22).
6. **Content is JSON data (D17)**, loaded at startup, hot-reloaded in dev: materials → items → recipes → buildables → map pieces; recipes ask for **qualities and material classes**, not item IDs.

## 4. Libraries (verified Nov 2026)

| Purpose | Choice | Version | Notes |
|---|---|---|---|
| Terminal I/O | **crossterm** | 0.29.0 (Apr 2025) | Raw mode, events, synchronized updates, keyboard-enhancement flags; use via `ratatui::crossterm` so versions match |
| TUI | **ratatui** | 0.30.2 (Jun 2026) | Buffer-diffing; widgets for panels/menus/logs; map viewport as a **custom widget** writing cells directly |
| ECS (**deferred**, D19: plain structs until entity counts force a choice) | **bevy_ecs** standalone | 0.20.1 (Oct 2026) | Schedules, change detection, events; breaking changes every 3–4 months, so pin and upgrade deliberately |
| ECS alt | **hecs** | 0.11.2 (Oct 2026) | Minimal, stable; own scheduling; fallback if bevy churn hurts |
| ECS alt | shipyard | 0.11.5 (Jul 2026) | Viable, smaller community |
| Serialisation | **serde** | 1.0.229 | |
| Content format | **JSON** (D17) via serde_json | 1.0.154 | `deny_unknown_fields` turns typos into load errors |
| Content schema | **schemars** | 1.2.3 (Oct 2026) | JSON Schema from Rust types, for editor completion/validation |
| Save files | **postcard** + zstd | postcard 1.2.0 (Nov 2026) | Compact binary; version the save schema from the first save. (Later found unable to round-trip `World`; saves stayed JSON, see [06-map-storage-experiment.md](../scoping/06-map-storage-experiment.md)) |
| Scripting (deferred) | **rhai** or **mlua** | 1.27.0 / 0.12.3 | Rhai pure Rust, sandboxed, WASM-friendly; mlua faster and familiar to modders but C dependency hurts WASM. **No scripting until data-only content clearly hits limits** |
| Pathfinding | **pathfinding** | 4.16.0 (Sep 2026) | A\*, Dijkstra, BFS; plus in-house Dijkstra maps |
| Noise/procgen | noise / fastnoise-lite | 0.9.0 / 1.1.1 | Stable, slow-moving |
| Release packaging | **cargo-dist** | 0.34.0 (Nov 2026) | GitHub release binaries and installers |
| Browser | **ratzilla** | 0.3.1 (Jun 2026) | Ratatui on WASM (DOM, Canvas, WebGL2); prove with an early spike |
| SSH server | russh | 0.65.4 (Nov 2026) | Not needed: single-player over SSH is tmux (D3) |
| Snapshot tests | ratatui `TestBackend` + insta | n/a | UI regression without a real terminal |
| Coverage | **cargo-llvm-cov** | 0.9.2 (Nov 2026) | `--fail-under-lines` as gate (D20); cargo-tarpaulin 0.37.6 is the Linux-only alternative |
| Complexity | **lizard** | 1.26.1 | Per-function CCN for Rust; `-C 10 -w` fails over 10; Clippy's `cognitive_complexity` only a coarse guard |

**Avoid (stale):** `bracket-lib`/`rltk` (Oct 2022), `legion` (2021), `specs` (2023), `tcod` (2019), `doryen-rs` (2022): good tutorials, not foundations for a multi-year project.

## 5. The terminal as a platform

- **Colour:** truecolor is near-universal (Ghostty, kitty, WezTerm, iTerm2, Windows Terminal, GNOME/VTE, Alacritty, foot), but fall back to **256 colours** (check `COLORTERM`, offer a setting) since SSH chains and multiplexers degrade it; palette must survive 16 colours; never colour alone (glyph shape carries meaning too, for colour blindness).
- **Glyphs:** safe = printable ASCII, box drawing (`─│┌┐└┘├┤┬┴┼`, double-line), block elements (`░▒▓█▀▄`), a hand-picked Latin-1/math set. Avoid emoji, East Asian wide and ambiguous-width characters (terminals disagree; grid breaks). Keep one data-driven glyph table so tilesets can be swapped in.
- **Rendering:** ratatui diffs frames; wrap each in **synchronized output** (DEC mode 2026, crossterm `BeginSynchronizedUpdate`/`EndSynchronizedUpdate`) to prevent tearing (unsupported terminals ignore it); redraw only on input or animation, so idle CPU is near zero.
- **Input:** keyboard first, fully remappable keymap from day one. The **kitty keyboard protocol** (kitty, Ghostty, WezTerm, foot) via crossterm enhancement flags only as progressive enhancement, never required (older terminals, many SSH paths and default tmux don't pass it): **default keymap works with plain keys** (D16). Mouse optional (click to look, scroll log; useful in browser).
- **Screen size:** minimum **80×24** (panels collapse), target 120×40+; layout reflows with terminal size.
- **tmux over SSH (D16):** test inside tmux every time. Escape delay: `set -sg escape-time 10`. Truecolor: `set -as terminal-features ',xterm-256color:RGB'` (else 256 colours). Sync output: tmux 3.4+ with `set -as terminal-features ',xterm*:sync'` (without, frames still draw, less atomic). Resizes arrive as events, so reflow any time. Mouse needs `set -g mouse on`, another reason to keep it optional.
- **Windows:** best-effort; crossterm handles the console, Windows Terminal should work.

## 6. Testing strategy (from day one)

| Layer | Test |
|---|---|
| Determinism | Same seed + command script gives byte-identical state hashes after N turns |
| Soak | Headless 100k turns of random-walk inputs: no panics, conserved quantities (gas mass, energy) within tolerance |
| Systems | Unit tests for flow solvers, power solving, recipe resolution |
| Content | Load every data file: references resolve, no orphan recipes, every item obtainable |
| UI | `TestBackend` snapshot tests of rendered screens |

## 7. Technical risks

| Risk | Likelihood | Mitigation |
|---|---|---|
| Atmosphere/fluid solvers slow or unstable | Medium | Simple diffusion over fixed ticks on dense arrays; profile early; full rate only in reality bubble |
| bevy_ecs API churn | High | Pin; upgrade per release in a dedicated PR; keep ECS behind a thin module; hecs fallback |
| Terminal inconsistency | Medium | Conservative glyphs, capability detection, 256-colour fallback, terminal test matrix |
| WASM/browser surprises | Medium | Keep sim free of std I/O, threads, system clock; Ratzilla spike in M0 |
| Scope creep from "systems depth" | **High** | Strict MVP; add a system only when it serves the loop |

## Sources

- Ratatui: [v0.30 highlights](https://ratatui.rs/highlights/v030/) · [GitHub releases](https://github.com/ratatui-org/ratatui/releases)
- Ratzilla: [docs.rs](https://docs.rs/crate/ratzilla/0.3.1) · [lib.rs](https://lib.rs/crates/ratzilla)
- Bubble Tea / Charm v2: [Charm v2 announcement](https://charm.land/blog/v2/) · [Bubble Tea releases](https://github.com/charmbracelet/bubbletea/releases) · [Wish v2](https://newreleases.io/project/github/charmbracelet/wish/release/v2.0.0) · [How snakes.run works](https://eieio.games/how-snake) · [Terminal Trove SSH apps](https://terminaltrove.com/categories/ssh-apps/)
- Bevy ECS: [Bevy 0.20](https://bevy.org/news/bevy-0-20/) · [Bevy 0.19](https://bevy.org/news/bevy-0-19/) · [bevy_ecs docs](https://docs.rs/bevy_ecs)
- Textual: [PyPI](https://pypi.org/project/textual/8.2.6/) · [Debian tracker](https://tracker.debian.org/textual)
- Terminal protocols: [Ghostty: synchronized output](https://ghostty.org/docs/help/synchronized-output) · [Ghostty features](https://ghostty.org/docs/features) · [Synchronized output spec](https://github.com/contour-terminal/vt-extensions/blob/master/synchronized-output.md) · [kitty keyboard protocol](https://sources.debian.org/src/kitty/0.46.1-1/docs/keyboard-protocol.rst)
- Example Rust terminal roguelikes: [Crawlfest](https://blog.hofstede.it/crawlfest-building-a-terminal-roguelike-in-rust/) · [rlddtcrt (ratatui + hecs)](https://codeberg.org/hiecaq/rlddtcrt)
- Version data: crates.io API, PyPI JSON API and proxy.golang.org, queried 2026-11-26.
