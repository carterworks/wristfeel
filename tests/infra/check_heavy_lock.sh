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

wait_for_start() {
  local tag="$1" file="$2" tick
  for tick in $(seq 1 9000); do
    if grep -q "^start $tag " "$file" 2>/dev/null; then return 0; fi
    if [ $((tick % 300)) -eq 0 ]; then
      echo "   waiting for $tag to start for $((tick / 10))s" >&2
    fi
    sleep 0.1
  done
  return 1
}

run_slot() {
  RISTAR_VERIFY_SLOTS=2 "$dev" --verify-slot -- bash "$self" __probe "$@"
}

echo "== verification slots run beside a heavy command, at most RISTAR_VERIFY_SLOTS at once"
slots="$work/slots.txt"
run_heavy holder 120 "$slots" & pholder=$!
wait_for_start holder "$slots" || fail "the heavy holder never acquired the lock"
run_slot v1 8 "$slots" & s1=$!
run_slot v2 8 "$slots" & s2=$!
wait_for_start v1 "$slots" || fail "slot probe v1 never started"
wait_for_start v2 "$slots" || fail "slot probe v2 never started"
run_slot v3 2 "$slots" & s3=$!
verify_out="$work/verify-leaf.out"
"$dev" verify-leaf FN=02B758 CANDIDATE=tests/verify_leaf/accepted/straight_line \
  STATES=200 LABEL=check-heavy-lock-a >"$verify_out" 2>&1 & r1=$!
"$dev" verify-leaf FN=02B758 CANDIDATE=tests/verify_leaf/accepted/straight_line \
  STATES=200 LABEL=check-heavy-lock-b >"$verify_out.b" 2>&1 & r2=$!
wait "$s1" || fail "slot probe v1 failed"
wait "$s2" || fail "slot probe v2 failed"
wait "$s3" || fail "slot probe v3 failed"
wait "$r1" || fail "verify-leaf beside a heavy command failed: $(tail -3 "$verify_out")"
wait "$r2" || fail "verify-leaf beside a heavy command failed: $(tail -3 "$verify_out.b")"
printf 'end verify %s\n' "$(date +%s%N)" >>"$slots"
grep -q '^PASS: verify-leaf FN=02B758' "$verify_out" || fail "verify-leaf a: $(tail -1 "$verify_out")"
grep -q '^PASS: verify-leaf FN=02B758' "$verify_out.b" || fail "verify-leaf b: $(tail -1 "$verify_out.b")"
grep -q '^start holder' "$slots" && ! grep -q '^end holder' "$slots" ||
  fail "the heavy holder ended before the verifications did; the overlap proves nothing"
read -r e0 e1 <<<"$(span_of "$slots" v1)"
read -r f0 f1 <<<"$(span_of "$slots" v2)"
read -r g0 g1 <<<"$(span_of "$slots" v3)"
overlap "$e0" "$e1" "$f0" "$f1" || fail "two slot probes did not overlap ($e0..$e1 vs $f0..$f1)"
first_end=$((e1 < f1 ? e1 : f1))
[ "$g0" -ge "$first_end" ] || fail "a third probe ran with RISTAR_VERIFY_SLOTS=2 busy ($g0 < $first_end)"
wait "$pholder" || fail "the heavy holder failed"
echo "   v1 and v2 overlapped, v3 waited for a free slot, two verify-leaf runs (different LABELs) passed while the heavy lock was held"

mem_available_mb() {
  awk '/^MemAvailable:/ { print int($2 / 1024) }' /proc/meminfo
}

uncapped_dev() {
  env -u RISTAR_MEM_CAPPED "$@"
}

if systemd-run --user --scope -q -- true >/dev/null 2>&1; then
  echo "== a command that allocates past RISTAR_MEM_MAX is killed, reported, and nothing else is"
  sleep 120 & bystander=$!
  before="$(mem_available_mb)"
  set +e
  uncapped_dev RISTAR_MEM_MAX=256M RISTAR_MEM_SWAP_MAX=0 "$dev" -- \
    python3 -c 'big = bytearray(1 << 30); print("allocated", len(big))' \
    >"$work/cap.out" 2>"$work/cap.err"
  rc=$?
  set -e
  after="$(mem_available_mb)"
  [ "$rc" = 137 ] || fail "allocation past the cap exited $rc, want 137 (stderr: $(cat "$work/cap.err"))"
  grep -q 'allocated' "$work/cap.out" && fail "the allocation past the cap completed"
  grep -q 'dev: KILLED: the command exceeded the memory cap RISTAR_MEM_MAX=256M' "$work/cap.err" ||
    fail "no cap message on stderr: $(cat "$work/cap.err")"
  kill -0 "$bystander" 2>/dev/null || fail "a process outside the capped command died"
  kill "$bystander"
  wait "$bystander" 2>/dev/null || true
  [ $((before - after)) -lt 512 ] || fail "available memory fell from ${before}M to ${after}M"
  echo "   killed at the cap, bystander alive, MemAvailable ${before}M before, ${after}M after"

  echo "== an out-of-memory kill from outside the command is not reported as the command's cap"
  probe_slice="ristar-heavy-lock-probe-$$.slice"
  systemctl --user set-property --runtime "$probe_slice" MemoryMax=128M MemorySwapMax=0 ||
    fail "could not limit the probe slice"
  set +e
  uncapped_dev RISTAR_MEM_SLICE="$probe_slice" RISTAR_MEM_MAX=1G RISTAR_MEM_SWAP_MAX=0 "$dev" -- \
    python3 -c 'big = bytearray(512 << 20); print("allocated", len(big))' \
    >"$work/slice.out" 2>"$work/slice.err"
  rc=$?
  set -e
  systemctl --user revert "$probe_slice" >/dev/null 2>&1 || true
  [ "$rc" = 137 ] || fail "allocation past the parent slice exited $rc, want 137 (stderr: $(cat "$work/slice.err"))"
  grep -q 'dev: KILLED by an out-of-memory kill outside this command' "$work/slice.err" ||
    fail "a kill by the parent slice was not told apart from the cap: $(cat "$work/slice.err")"
  grep -q 'exceeded the memory cap' "$work/slice.err" &&
    fail "a kill by the parent slice was blamed on the command's cap: $(cat "$work/slice.err")"

  echo "== a command under the cap runs normally"
  uncapped_dev RISTAR_MEM_MAX=256M RISTAR_MEM_SWAP_MAX=0 "$dev" -- \
    python3 -c 'small = bytearray(64 << 20)' || fail "64M under a 256M cap failed"

  echo "== a nested ./dev runs in the outer cgroup, not in a second one"
  outer_inner="$(uncapped_dev "$dev" -- bash -c \
    'cat /proc/self/cgroup; "$0" -- cat /proc/self/cgroup' "$dev")"
  [ "$(printf '%s\n' "$outer_inner" | sort -u | wc -l)" = 1 ] ||
    fail "nested ./dev changed cgroup: $outer_inner"
  case "$outer_inner" in
    *ristar-dev-*.scope*) ;;
    *) fail "the outer ./dev did not run in a capped scope: $outer_inner" ;;
  esac

  echo "== a timeout around ./dev ends the capped command too"
  rm -f "$work/child.pid"
  set +e
  uncapped_dev timeout 5 "$dev" -- bash -c 'echo $$ >"$0"; exec sleep 60' "$work/child.pid"
  rc=$?
  set -e
  [ "$rc" = 124 ] || fail "timeout exited $rc, want 124"
  sleep 1
  [ -s "$work/child.pid" ] || fail "the capped command never started"
  if kill -0 "$(cat "$work/child.pid")" 2>/dev/null; then
    kill "$(cat "$work/child.pid")"
    fail "the capped command outlived the timeout around ./dev"
  fi
else
  echo "== systemd-run --user is unavailable here: the cap cases are skipped"
fi

echo "== without systemd-run, ./dev warns and runs the command uncapped"
fake="$work/no-systemd"
mkdir -p "$fake"
printf '#!/bin/sh\nexit 1\n' >"$fake/systemd-run"
chmod +x "$fake/systemd-run"
fallback="$(uncapped_dev PATH="$fake:$PATH" "$dev" -- echo ran 2>"$work/fallback.err")" ||
  fail "the fallback run failed: $(cat "$work/fallback.err")"
[ "$fallback" = ran ] || fail "the fallback run printed '$fallback'"
grep -q 'warning: systemd-run --user is unavailable' "$work/fallback.err" ||
  fail "no warning without systemd-run: $(cat "$work/fallback.err")"

echo "== a check's PASS line is the last line, with no make directory line after it"
last="$("$dev" check-sync-lists 2>&1 | tail -1)"
case "$last" in
  PASS:*) ;;
  *) fail "the last line of ./dev check-sync-lists is '$last'" ;;
esac

echo "PASS: check-heavy-lock"
