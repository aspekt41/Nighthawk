# Agent tools

Python 3 stdlib scripts that prevent common agent mistakes. Run from the
repo root. Tested by `agent-tools/test_tools.py` (run by `scripts/check.sh`).

## `show.py`: read a file as it really is

Runs `cargo fmt` on Rust files, then shows matches, a range or the whole file,
so text you copy into an edit is what's actually there. Use it instead of
`cat`, `sed -n` or `grep -n` before editing.

```sh
agent-tools/show.py crates/nighthawk-sim/src/world.rs "fn cut" -C 10
agent-tools/show.py crates/nighthawk-sim/src/world.rs "fn cut" -A 30
agent-tools/show.py data/README.md --lines 40:80
agent-tools/show.py crates/nighthawk-sim/src/pos.rs   # whole file (first 300 lines)
```

Args: `FILE [PATTERN]` (regex); `-F` plain text; `-C N` context (default 3);
`-A N` / `-B N` lines after / before instead of `-C`; `--lines A:B` a range;
`--all` whole file however long; `--no-format` skip `cargo fmt`.
Exit 1 if the pattern matches nothing, else 0.

## `replace.py`: exact edits that survive rustfmt

Applies OLD/NEW blocks from stdin to one file, all or nothing. Use it for
every edit to an existing file, not ad-hoc Python or `sed`. To insert, put an
anchor in OLD and anchor plus new lines in NEW; to delete, leave NEW empty.

```sh
agent-tools/replace.py crates/nighthawk-sim/src/world.rs <<'EDITS'
<<<< OLD
    fn shut(&mut self, at: Pos) -> Vec<Event> {
==== NEW
    /// Shuts the door at `at`.
    fn shut(&mut self, at: Pos) -> Vec<Event> {
>>>> END
EDITS
```

Quote the heredoc word (`'EDITS'`) so the shell leaves `$` and backticks alone.

Matching rules:
- Formats Rust files before matching and after editing.
- Ignores whitespace, line breaks and (in Rust) a comma before `)`, `]`, `}`.
- Each OLD must match exactly one place, at word edges (`Action::Cut` won't
  match inside `RecipeAction::Cut`). A miss or double match writes nothing;
  the error names the closest text or all matching lines.
- If OLD ends in a comma, the file's following comma is replaced too.
- A line of only `...` in OLD stands for everything between: the head must
  match one place, the tail is the first match after it. Make the tail
  distinctive (not just `}`).

Flags: `--dry-run` check only; `--all` replace every match (renames; make OLD
distinctive); `--no-format` skip `cargo fmt`; `--allow-broken` keep an edit
even if the result no longer parses (otherwise the file is restored).
Exit 0 on success (and dry-run), 1 on any failure.

## `bless.py`: update a snapshot on purpose

Runs a test, takes the actual value from its `left:` line, writes it into the
snapshot constant, and reruns to confirm. Use when output changed deliberately
(e.g. save layout and `SAVE_VERSION`); read the diff afterwards. The test must
be `assert_eq!(actual, CONST)`, actual first.

```sh
agent-tools/bless.py the_save_format_is_stable crates/nighthawk-sim/src/save.rs EXPECTED_SAVE
```

Args: `TEST FILE CONST`; `-p CRATE` test one crate; `--dry-run` print the new
text only. If tests don't compile it lists the errors. Exit 0 on success, 1 on failure.

## `play.py`: play the game and see the screen

Builds the game, runs it in a private `nhtest` tmux session with a scratch
save folder, sends keys, waits for the screen to settle, prints it and cleans
up. Use it instead of hand-written tmux. Keys: plain characters, `{Name}`
for named keys (`{Esc}`, `{Enter}`, `{Up}`), `{k*5}` repeats, `{show}`
snapshots midway, `{wait:5000}` pauses (ms). Each argument is a step.

```sh
agent-tools/play.py 'llk.'
agent-tools/play.py '{k*5}{l*23}>' '{show}' jjj
agent-tools/play.py 'lelg{h*3}ehhx' --grep 'cut through|Pos'
agent-tools/play.py lll --twice
agent-tools/play.py --ship nighthawk ...
agent-tools/play.py --edit /tmp/copy.json '/locker{Enter}n'
agent-tools/play.py --no-seed n
```

Flags: `--seed N` (default 42); `--no-seed` start on the title menu; `--size WxH`
(default 80x24); `--save-dir DIR` keep saves (to test Continue); `--data DIR`
use this data folder; `--ship NAME` start on `data/maps/NAME`; `--edit FILE`
open the level editor (`S` saves over the file: pass a copy, never `data/`);
`--lines A:B` only those screen rows (1-based); `--grep REGEX` only matching
lines; `--twice` play twice and compare screens; `--no-build` skip `cargo build`.
Exit 1 if the game exits (screen shows its message and `[game exited: N]`),
2 on bad arguments or a failed build.

## `compare.py`: does an older sim play the same random games?

Plays random games (from `crates/nighthawk-sim/examples/fuzz_play.rs`) on an
older commit and the working tree and compares every command's events, state
hash and save (D90). Use after any change that should leave the game as it
was: speed-up, refactor, tidy-up. A `STALE` line (kept map data out of date)
or a crash on either side also fails.

```sh
agent-tools/compare.py                             # vs where this branch left master
agent-tools/compare.py --base HEAD                 # just uncommitted changes
agent-tools/compare.py --runs 10 --commands 1000
agent-tools/compare.py --ships bench --modes wear,bare --debug
agent-tools/compare.py --base HEAD --events-only   # content-only change
```

Flags: `--base REF` commit, tag or branch; `--runs N` games per ship and mode
(default 4); `--first-seed N` (default 1); `--commands N` per game (default
400); `--ships` `bench`, `today` or both; `--modes` from `kit` (tools at
start), `wear` (random conditions), `bare` (real start), `wear+bare`
(default `kit,wear`); `--debug` debug build, slower but catches overflow
(default release); `--jobs N` parallel games (default all cores);
`--events-only` skip state hash and save, since content is part of state and
changes every hash.

The base is a git worktree in `target/compare/base`, kept with its build. If
the sim's public API changed since the base, it won't build: use a newer base.
Exit 0 if all matched, 1 if any differed (find out why before going on), 2 if
it couldn't build.
