# Contributing to Nighthawk

The human workflow, for people and AI agents alike (agents also read
[AGENTS.md](AGENTS.md)). Tools: [TOOLING.md](TOOLING.md). Code layout:
[ARCHITECTURE.md](ARCHITECTURE.md).

Nighthawk is a turn-based terminal survival game: reclaim a dead starship one
sealed room at a time, with depth in the simulation.

## Read first

| Read | When |
|---|---|
| [Decision log](docs/scoping/03-decisions.md) | Before any design or architecture work; don't contradict a decision |
| [Roadmap](docs/scoping/02-scope-and-roadmap.md) | To find the next step (M0–M7) and what's out of scope |
| [M3 handoff](docs/scoping/04-m3-handoff.md) | Before starting M3 |
| [Tech stack](docs/research/03-terminal-tech-stack.md) | Before adding a library or touching terminal handling |
| [Progression loop](docs/research/02-progression-loop-design.md) | Before designing a game system |

## Rules

Breaking one is a design change: record a new decision first. The seven rules
(pure sim, determinism, time moves only through `World::apply`, 3D positions,
content as strict JSON, plain keys, no `unsafe`) are spelled out in
[AGENTS.md](AGENTS.md#architecture-rules-do-not-break).

## Workflow

1. **Small step:** the next unchecked roadmap item; split it if big.
2. **Tests with the code**: normal case, edge cases and every error path.
   Name them as behaviour (`bumping_a_wall_costs_no_time`).
3. **Gates:** `scripts/check.sh` must pass with nothing skipped. Functions stay
   under 60 lines, 4 nesting levels, CCN 10. Never loosen a threshold, add
   `#[allow]`, or skip or weaken a test; ask the owner.
4. **Run the game** and check the change works ([TOOLING.md](TOOLING.md#playing-headlessly)).
5. **Update docs in the same commit:**

| Change | Update |
|---|---|
| Finished a roadmap step | Tick it in `docs/scoping/02-scope-and-roadmap.md` |
| Design, tech or process choice | Add a `D<n>` row to `docs/scoping/03-decisions.md` |
| How to run, play or check | `README.md`, [TOOLING.md](TOOLING.md) |
| Content format | [data/README.md](data/README.md) |

6. **Commit.**

Done means: gates pass, CI is green on Linux and macOS, the game runs and the
change works, docs match the code.

## Style

- `cargo fmt`, no arguments.
- Comments explain *why* in plain English for a Rust learner; explain an idiom
  the first time it appears in a file.
- Each module opens with `//!`; each public item has `///`.
- Errors are enums that say what went wrong and where, with a `Display` a
  content author can act on.
- Prefer small functions and tables over long `match`es or deep nesting.

## Content and dependencies

Content needs no Rust: see [data/README.md](data/README.md), then `cargo test`
(the content test loads every map). Dependencies: only maintained crates,
exact versions ([TOOLING.md](TOOLING.md#dependencies)); fewer is better.

## Commits

One logical change per commit, with code, tests and docs. Imperative summary
under about 72 characters ("Load the starting room from JSON"); the body says
what and why. Never commit `target/`, editor settings or secrets.
