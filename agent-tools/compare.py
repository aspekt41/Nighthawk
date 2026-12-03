#!/usr/bin/env python3
"""Play random games on an older version of the sim and on the working
tree, and say whether they played exactly the same (D90).

A change that should only make the sim faster or tidier must not change
the game by a single bit. The tests check scripted games; this plays many
random ones: walking, waiting, every action the interact menu allows,
building, crafting, climbing, sleeping, saving and loading (sometimes
moving the player through the save), on the benchmark ship and today's
ship, optionally with everything worn so it breaks and is mended. After
every command both versions print a hash of the events, the state and the
whole save, and the two outputs must match line for line.

    agent-tools/compare.py                       # against where this branch left master
    agent-tools/compare.py --base 352f537        # against any commit, tag or branch
    agent-tools/compare.py --runs 10 --commands 1000
    agent-tools/compare.py --ships bench --modes wear --debug
    agent-tools/compare.py --base HEAD           # uncommitted changes only

How: it checks the base out as a git worktree in target/compare/base,
kept there with its build (target/compare/target-base) so later runs
start quicker (`git worktree list` shows it; `cargo clean` removes it, and
the next run makes it again), copies in
the harness from the working tree (examples/fuzz_play.rs and the ships it
uses, with lines marked "[new only]" taken out, for bases from before
World::check_kept), builds both in release mode (or debug with --debug,
which also catches arithmetic overflow), and runs each game on both at
once, several at a time.

What it can't do: the harness must compile against the base, so if the
sim's public API has changed since (a command renamed, say), the base
build fails and it says so. Compare against a newer base, or make the
harness work with both.

Exit status: 0 if every game matched; 1 if any differed, crashed on one
side, or reported stale kept state; 2 if it couldn't build or run.
Only the Python standard library is used.
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from show import repo_root

# The harness and what it needs, copied from the working tree into the
# base so both play exactly the same games.
HARNESS = [
    "crates/nighthawk-sim/examples/fuzz_play.rs",
    "crates/nighthawk-sim/tests/bench_ship/mod.rs",
    "crates/nighthawk-sim/tests/common/mod.rs",
]
NEW_ONLY = "[new only]"
EXAMPLE = "fuzz_play"
SHIPS = ["bench", "today"]
MODES = ["kit", "wear", "bare", "wear+bare"]
# Things worth counting in a game, to show what it exercised.
NOTABLE = [
    "BrokeDown", "Maintained", "PoweredDown", "Powered ", "Transformed",
    "Built", "Rewired", "AirEscaping", "Slept", "BlackedOut", "reloaded",
    "RELOAD FAILED", "STALE",
]


def strip_new_only(text):
    """`text` without its lines marked "[new only]", for an older base."""
    lines = text.splitlines(keepends=True)
    return "".join(line for line in lines if NEW_ONLY not in line)


def events_only(text):
    """`text` without each command's state hash and save fingerprint, so
    only the events are compared: for a change to content alone, which
    changes every hash (the content is part of the state) but no event."""
    return re.sub(r" hash=[0-9a-f]+ save=[0-9a-f]+", "", text)


def first_difference(old, new):
    """The first line two outputs differ at, as (line number from 1, old
    line, new line), with None for a line one side doesn't have; or None
    if they're the same."""
    old_lines, new_lines = old.splitlines(), new.splitlines()
    for n in range(max(len(old_lines), len(new_lines))):
        a = old_lines[n] if n < len(old_lines) else None
        b = new_lines[n] if n < len(new_lines) else None
        if a != b:
            return n + 1, a, b
    return None


def tally(output):
    """How often each notable thing happened in a game's output, for the
    things that happened at all."""
    counts = {name.strip(): output.count(name) for name in NOTABLE}
    return {name: n for name, n in counts.items() if n}


def plan(ships, modes, runs, first_seed):
    """Every game to play, as (ship, seed, flags)."""
    return [
        (ship, seed, mode.split("+") if mode != "kit" else [])
        for ship in ships
        for mode in modes
        for seed in range(first_seed, first_seed + runs)
    ]


def default_base(root):
    """Where this branch left the main branch: the merge base of HEAD and
    the first of origin's HEAD, origin/master, origin/main, master or main
    that exists."""
    for ref in ["origin/HEAD", "origin/master", "origin/main", "master", "main"]:
        found = git(root, "merge-base", "HEAD", ref, check=False)
        if found.returncode == 0:
            return found.stdout.strip()
    raise SystemExit("compare: no main branch found; pass --base REF")


def git(root, *args, check=True):
    return subprocess.run(["git", "-C", str(root), *args], capture_output=True,
                          text=True, check=check)


def check_out(root, ref, folder):
    """Checks `ref` out at `folder` as a detached worktree and copies the
    harness in. A worktree left there by an earlier run is reused, moved
    to `ref`: only the files that differ change, so cargo rebuilds only
    what it must."""
    moved = (folder / ".git").exists() and git(
        folder, "checkout", "--quiet", "--force", "--detach", ref, check=False).returncode == 0
    if not moved:
        shutil.rmtree(folder, ignore_errors=True)
        git(root, "worktree", "prune")
        git(root, "worktree", "add", "--quiet", "--force", "--detach", str(folder), ref)
    for name in HARNESS:
        target = folder / name
        target.parent.mkdir(parents=True, exist_ok=True)
        text = (root / name).read_text()
        target.write_text(strip_new_only(text) if name.endswith(EXAMPLE + ".rs") else text)


def build(folder, target_dir, debug):
    """Builds the harness in `folder`; returns its binary, or exits with
    the build's errors."""
    profile = [] if debug else ["--release"]
    env = dict(os.environ, CARGO_TARGET_DIR=str(target_dir))
    done = subprocess.run(
        ["cargo", "build", "--quiet", *profile, "-p", "nighthawk-sim", "--example", EXAMPLE],
        cwd=folder, env=env, capture_output=True, text=True)
    if done.returncode != 0:
        print(f"compare: building {folder} failed:\n{done.stderr[-3000:]}", file=sys.stderr)
        raise SystemExit(2)
    return target_dir / ("debug" if debug else "release") / "examples" / EXAMPLE


def play(binary, game, commands):
    """Plays one game; returns (exit status, output, the end of stderr)."""
    ship, seed, flags = game
    done = subprocess.run([str(binary), ship, str(seed), str(commands), *flags],
                          capture_output=True, text=True)
    return done.returncode, done.stdout, done.stderr[-1500:]


def judge(game, old, new, events=False):
    """One line (or a few) saying how a game went, and whether it passed.
    With `events`, only the events are compared (see `events_only`)."""
    ship, seed, flags = game
    name = f"{ship} seed {seed} {'+'.join(flags) or 'kit'}"
    (old_status, old_out, old_err), (new_status, new_out, new_err) = old, new
    if old_status != 0 or new_status != 0:
        crashed = [f"{side} exited {s}: {err.strip()[-600:]}"
                   for side, s, err in [("old", old_status, old_err), ("new", new_status, new_err)]
                   if s != 0]
        return False, f"CRASH {name}\n  " + "\n  ".join(crashed)
    if events:
        old_out, new_out = events_only(old_out), events_only(new_out)
    difference = first_difference(old_out, new_out)
    counts = tally(new_out)
    if difference:
        line, a, b = difference
        return False, f"DIFF {name} at line {line}\n  old: {a}\n  new: {b}"
    if "STALE" in counts:
        stale = next(line for line in new_out.splitlines() if line.startswith("STALE"))
        return False, f"STALE {name}: {stale}"
    shown = ", ".join(f"{n} {what}" for what, n in counts.items())
    return True, f"same {name} ({len(new_out.splitlines())} lines; {shown or 'nothing notable'})"


def parse_args(argv):
    parser = argparse.ArgumentParser(
        description="Compare random games on an older sim and the working tree.")
    parser.add_argument("--base", help="the commit to compare with (default: where "
                        "this branch left the main branch)")
    parser.add_argument("--runs", type=int, default=4, help="games per ship and mode")
    parser.add_argument("--first-seed", type=int, default=1)
    parser.add_argument("--commands", type=int, default=400, help="commands per game")
    parser.add_argument("--ships", default=",".join(SHIPS), help="bench, today or both")
    parser.add_argument("--modes", default="kit,wear",
                        help=f"comma-separated, from {', '.join(MODES)}")
    parser.add_argument("--debug", action="store_true",
                        help="debug builds: slower, but catch overflow")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 2)
    parser.add_argument("--events-only", action="store_true",
                        help="compare events, not state hashes and saves: for a "
                        "change to content alone, which changes every hash")
    args = parser.parse_args(argv)
    ships, modes = args.ships.split(","), args.modes.split(",")
    unknown = [s for s in ships if s not in SHIPS] + [m for m in modes if m not in MODES]
    if unknown or args.runs < 1 or args.commands < 1:
        parser.error(f"unknown or empty: {', '.join(unknown) or 'runs and commands must be 1 or more'}")
    args.games = plan(ships, modes, args.runs, args.first_seed)
    return args


def main(argv=None):
    args = parse_args(sys.argv[1:] if argv is None else argv)
    root = repo_root(Path.cwd())
    base = args.base or default_base(root)
    commit = git(root, "rev-parse", "--short", base).stdout.strip()
    work = root / "target" / "compare"
    folder = work / "base"
    print(f"comparing {commit} with the working tree: {len(args.games)} games "
          f"of {args.commands} commands")
    check_out(root, base, folder)
    old_bin = build(folder, work / "target-base", args.debug)
    new_bin = build(root, root / "target", args.debug)
    with ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        olds = pool.map(lambda g: play(old_bin, g, args.commands), args.games)
        news = pool.map(lambda g: play(new_bin, g, args.commands), args.games)
        results = [judge(g, o, n, args.events_only)
                   for g, o, n in zip(args.games, olds, news)]
    for _, line in results:
        print(line)
    failed = sum(1 for ok, _ in results if not ok)
    print(f"{len(results) - failed} of {len(results)} games played the same")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
