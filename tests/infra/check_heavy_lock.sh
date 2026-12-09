#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
self="$root/tests/infra/check_heavy_lock.sh"
work="$root/build/work/locktest"
dev="${RISTAR_DEV_BIN:-$root/dev}"

probe() {
  local tag="$1" seconds="$2" file="$3" nest="${4:-}"
  printf 'start %s %s\n' "$tag" "$(date +%s%N)" >>"$file"
  sleep "$seconds"
  if [ -n "$nest" ]; then
    timeout 30 "$dev" --heavy -- true || { echo "probe: nested heavy call failed" >&2; exit 1; }
    timeout 30 "$dev" -- true || { echo "probe: nested light call failed" >&2; exit 1; }
    timeout 60 "$dev" rom-check || { echo "probe: nested make target failed" >&2; exit 1; }
  fi
  printf 'end %s %s\n' "$tag" "$(date +%s%N)" >>"$file"
}

if [ "${1:-}" = "__probe" ]; then
  shift
  probe "$@"
  exit 0
fi

fail() {
  echo "FAIL: check-heavy-lock $*" >&2
  exit 1
}

span() {
  awk -v tag="$2" '
    $1 == "start" && $2 == tag { s = $3 }
    $1 == "end" && $2 == tag { e = $3 }
    END { if (s == "" || e == "") exit 1; printf "%s %s\n", s, e }
  ' "$1"
}

span_of() {
  span "$1" "$2" || fail "probe $2 left no start/end pair in $1"
}

overlap() {
  [ "$1" -lt "$4" ] && [ "$3" -lt "$2" ]
}

run_heavy() {
  "$dev" --heavy -- bash "$self" __probe "$@"
}

run_light() {
  "$dev" -- bash "$self" __probe "$@"
}

rm -rf "$work"
mkdir -p "$work"

echo "== two heavy commands must not overlap"
serial="$work/serial.txt"
run_heavy one 3 "$serial" & p1=$!
run_heavy two 3 "$serial" & p2=$!
wait "$p1" || fail "heavy probe one failed"
wait "$p2" || fail "heavy probe two failed"
read -r a0 a1 <<<"$(span_of "$serial" one)"
read -r b0 b1 <<<"$(span_of "$serial" two)"
if overlap "$a0" "$a1" "$b0" "$b1"; then
  fail "heavy commands overlapped ($a0..$a1 vs $b0..$b1)"
fi

echo "== ./dev inside ./dev --heavy must not wait for its own lock"
nested="$work/nested.txt"
run_heavy nest 1 "$nested" nest || fail "./dev nested inside a heavy command failed"
span_of "$nested" nest >/dev/null

echo "== RISTAR_LOCK_TIMEOUT must give up with exit code 75"
hold="$work/hold.txt"
run_heavy hold 12 "$hold" & ph=$!
started=0
for tick in $(seq 1 9000); do
  if grep -q '^start hold ' "$hold" 2>/dev/null; then started=1; break; fi
  if [ $((tick % 300)) -eq 0 ]; then
    echo "   queued behind other heavy work for $((tick / 10))s" >&2
  fi
  sleep 0.1
done
[ "$started" = 1 ] || fail "our lock holder never acquired the lock"
set +e
RISTAR_LOCK_TIMEOUT=2 "$dev" --heavy -- true 2>"$work/timeout.err"
rc=$?
set -e
[ "$rc" = 75 ] || fail "RISTAR_LOCK_TIMEOUT=2 exited $rc, want 75"
grep -q 'gave up' "$work/timeout.err" || fail "no 'gave up' message on stderr"
wait "$ph" || fail "lock holder failed"

echo "== two light commands must overlap"
light="$work/light.txt"
run_light l1 8 "$light" & q1=$!
run_light l2 8 "$light" & q2=$!
wait "$q1" || fail "light probe one failed"
wait "$q2" || fail "light probe two failed"
read -r c0 c1 <<<"$(span_of "$light" l1)"
read -r d0 d1 <<<"$(span_of "$light" l2)"
if ! overlap "$c0" "$c1" "$d0" "$d1"; then
  fail "light commands did not overlap ($c0..$c1 vs $d0..$d1)"
fi

echo "PASS: check-heavy-lock"
