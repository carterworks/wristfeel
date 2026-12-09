#!/usr/bin/env bash
set -euo pipefail

rig=$1
cycles=$2
rom=$3
work=$4
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
frames=600
movie="$root/movies/idle.txt"

rm -rf "$work"
mkdir -p "$work"

fail() {
  echo "FAIL: check-rig-defer $*"
  exit 1
}

run_rig() {
  local name=$1
  shift
  if ! "$rig" --cycles "$cycles" --rom "$rom" --movie "$movie" \
      --frames "$frames" --out "$work/$name" --trace-hash "$work/$name.hash" \
      --trace-cycles "$@" 2>"$work/$name.err"; then
    tail -5 "$work/$name.err"
    fail "rig run $name failed"
  fi
}

end_line() {
  tail -n 1 "$1"
}

deferred_count() {
  sed -n 's/^RIG defer: deferred_instructions=\([0-9][0-9]*\) .*/\1/p' "$1"
}

echo "== (a) empty deferral file is identical to no deferral option"
: > "$work/empty.txt"
run_rig a-plain
run_rig a-empty --defer "$work/empty.txt"
cmp -s "$work/a-plain/hashes.txt" "$work/a-empty/hashes.txt" \
  || fail "(a) frame hashes differ"
cmp -s "$work/a-plain.hash" "$work/a-empty.hash" \
  || fail "(a) instruction trace hash differs"
echo "trace: $(end_line "$work/a-plain.hash")"
echo "trace: $(end_line "$work/a-empty.hash")"

echo "== (b) candidate deferral set: no violation, no trap"
[ -f "$root/build/gen/functions.json" ] \
  || fail "(b) build/gen/functions.json is missing - run ./dev build"
python3 "$root/tests/rig/deferred_set.py" \
  --functions "$root/build/gen/functions.json" --out "$work/candidates.txt" \
  "$root/candidates/fn_02B758" "$root/candidates/fn_015FC8" \
  "$root/candidates/fn_0C8A98"
run_rig b-defer --defer "$work/candidates.txt"
count=$(deferred_count "$work/b-defer.err")
[ -n "$count" ] || fail "(b) the rig wrote no deferred-instruction statistic"
[ "$count" -gt 0 ] || fail "(b) no deferred instruction was executed"
echo "deferred instructions executed: $count"
echo "trace: $(end_line "$work/b-defer.hash")"
python3 "$root/tools/compare_runs.py" "$work/a-plain" "$work/b-defer" \
  --name "deferred-vs-plain"

echo "== (c) hardware access from a deferred instruction aborts"
printf '004E50\n' > "$work/violation.txt"
set +e
"$rig" --cycles "$cycles" --rom "$rom" --movie "$movie" --frames "$frames" \
  --out "$work/c-violation" --defer "$work/violation.txt" 2>"$work/c-violation.err"
status=$?
set -e
[ "$status" -eq 5 ] || fail "(c) exit $status, want 5"
grep -qx 'DEFER VIOLATION pc=004E50 address=C00004' "$work/c-violation.err" \
  || fail "(c) the violation message is missing or different"
echo "exit=$status $(grep '^DEFER VIOLATION' "$work/c-violation.err")"

echo "PASS: check-rig-defer"
