#!/usr/bin/env bash
# The sim's speed benchmark (M4.3, decision D90): 8 hours of game time on
# the benchmark ship (sleeping), and on today's ship and the Nighthawk
# (waiting), in a release build. Prints how long each took and the state
# hash at the end.
#
#   scripts/bench.sh               # every ship, a full night
#   scripts/bench.sh nighthawk     # just the big ship (M4.4)
#   scripts/bench.sh bench         # just the benchmark ship
#   scripts/bench.sh today 2       # just today's ship, 2 hours
#
# The target is 5 s or less for the benchmark ship on the project's cloud
# container (see docs/scoping/05-m4.3-plan.md). Timings vary from machine
# to machine, so nothing fails on them: compare runs on the same machine.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo run --release --quiet -p nighthawk-sim --example bench_sleep -- "$@"
