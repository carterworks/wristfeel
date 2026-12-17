#!/usr/bin/env bash
# check-clean: `clean` removes the build products of mk/clean.mk and nothing else;
# `clean-cache` removes the derived caches; deliveries and the owner's data stay.
# Runs both targets on a planted scratch tree (BUILD=build/work/check-clean/build).
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
scratch=$root/build/work/check-clean
tree=$scratch/build

fail() { echo "FAIL: check-clean $*"; exit 1; }

rm -rf "$scratch"
plant() { mkdir -p "$(dirname "$tree/$1")"; printf 'planted\n' >"$tree/$1"; }
products="game-obj/src/platform/bus.o gen/gen_000.c ristar-headless oracle/refemu tests/no_core_dump.so
movies/runs/level1/check-sound/game/hashes.txt movies/long/idle-sound.log check-ref-pictures/level1/ref/hashes.txt
decomp-obj/fn.o gen-decomp/gen_000.c gen-decomp-verify/gen/gen_000.c ristar-decomp-headless test-times/test.txt
ristar.objs ristar-headless.objs ristar-trace.objs ristar-trace-defer.objs"
caches="cache/captures/ab/abcd/MANIFEST ref/level1/hashes.txt ref-sound/level1/capture.stamp
movies/coverage/level1/coverage.bin snapshots/level1/000600.snap"
kept="work/test-speed/DELIVERY-0.md work/0021o/notes.txt sessions/2026-12-10-1200.movie.txt
sessions/2026-12-10-1200.trap.txt sound/level1.wav movies/bin/ristar-trace"
for f in $products $caches $kept unclassified/thing; do plant "$f"; done

out=$(make --no-print-directory -C "$root" clean BUILD="$tree" 2>&1) || fail "clean failed: $out"
for f in $products; do [ ! -e "$tree/$f" ] || fail "clean left the product $f"; done
for f in $caches $kept; do [ -e "$tree/$f" ] || fail "clean deleted $f, which is not a build product"; done
[ -e "$tree/unclassified/thing" ] || fail "clean deleted an unclassified entry"
grep -q "kept $tree/unclassified" <<<"$out" || fail "clean did not name the unclassified entry: $out"
echo "ok clean removed $(wc -w <<<"$products") planted products and kept $(wc -w <<<"$caches $kept") planted caches, deliveries and sessions; it named the unclassified entry"

make --no-print-directory -C "$root" clean-cache BUILD="$tree" >/dev/null 2>&1 || fail "clean-cache failed"
for f in $caches; do [ ! -e "$tree/$f" ] || fail "clean-cache left the cache $f"; done
for f in $kept; do [ -e "$tree/$f" ] || fail "clean-cache deleted $f"; done
echo "ok clean-cache removed $(wc -w <<<"$caches") planted cache entries and kept the deliveries, sessions and recordings"

rm -rf "$scratch"
make --no-print-directory -C "$root" clean BUILD="$scratch/missing" >/dev/null 2>&1 || fail "clean of a missing build tree failed"
echo "PASS: check-clean"
