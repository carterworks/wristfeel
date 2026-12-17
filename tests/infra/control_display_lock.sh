#!/usr/bin/env bash
# Display-lock deadlock control on a private pool: a heavy exclusive target and a
# non-heavy exclusive target started one second apart, in both orders, and a dead
# exclusive holder with both waiters behind it.  Never uses the real pool.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
dev_src=${RISTAR_DEV_SRC:-$root/dev}
pool_src=${RISTAR_POOL_SRC:-$root/tools/slot_pool.py}
work=${RISTAR_DISPLAY_WORK:-$root/build/work/check-test-infra/control-display-lock}

rm -rf "$work"
mkdir -p "$work"
sb=$work/sandbox
mkdir -p "$sb/tools" "$sb/tests/infra"
cp "$dev_src" "$sb/dev"
chmod +x "$sb/dev"
cp "$pool_src" "$sb/tools/slot_pool.py"
printf 'check-backend-sdl 1 100 platform,play plain exclusive\ncheck-play 1 300 play paced nonzero=cases exclusive\n' \
  >"$sb/tests/infra/checks.txt"
cat >"$sb/Makefile" <<'EOF'
check-backend-sdl:
	@sleep 8
	@python3 tools/slot_pool.py exclusive "$$PAIR_TAG-heavy" -- bash -c 'echo "heavy-ran $$(date +%s%N)" >> ran.txt; echo "PASS: check-backend-sdl"'
check-play:
	@python3 tools/slot_pool.py exclusive "$$PAIR_TAG-light" -- bash -c 'echo "light-ran $$(date +%s%N)" >> ran.txt; echo "PASS: check-play"'
EOF

pool=$work/pool
export RISTAR_SLOT_POOL="$pool"
unset RISTAR_POOL_INHERITED RISTAR_POOL_INHERITED_CPU RISTAR_POOL_INHERITED_MEM \
  RISTAR_HEAVY_LOCK_HELD RISTAR_MEM_CAPPED RISTAR_MEM_MAX RISTAR_MEM_REPORT

launch() {
  local target=$1 tag=$2 out=$3
  setsid env RISTAR_DEV_SHELL=1 RISTAR_MEM_CAPPED=1 RISTAR_SLOT_POOL="$pool" \
    PAIR_TAG="$tag" "$sb/dev" "$target" >"$out" 2>&1 &
  launched_pid=$!
}

wait_markers() {
  local want=$1 limit=$2 since=$3 now
  while :; do
    local got=0
    if [ -f "$sb/ran.txt" ]; then
      got=$(wc -l <"$sb/ran.txt")
    fi
    if [ "$got" -ge "$want" ] && grep -q 'heavy-ran' "$sb/ran.txt" 2>/dev/null &&
      grep -q 'light-ran' "$sb/ran.txt" 2>/dev/null; then
      return 0
    fi
    now=$(date +%s)
    if [ $((now - since)) -ge "$limit" ]; then
      return 1
    fi
    sleep 0.2
  done
}

finish_pid() {
  local pid=${1:-} i
  [ -n "$pid" ] || return 0
  for i in $(seq 1 100); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1
  done
  if kill -0 "$pid" 2>/dev/null; then
    kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
    sleep 0.2
    kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true
  fi
  wait "$pid" 2>/dev/null || true
}

dump_pool() {
  echo "pool at timeout:" >&2
  python3 "$sb/tools/slot_pool.py" show >&2 || true
}

run_pair() {
  local order=$1 tag=$2 since p1 p2 result
  rm -f "$sb/ran.txt"
  since=$(date +%s)
  if [ "$order" = heavy-first ]; then
    launch check-backend-sdl "$tag-h" "$work/$tag-heavy.out"
    p1=$launched_pid
    sleep 1
    launch check-play "$tag-l" "$work/$tag-light.out"
    p2=$launched_pid
  else
    launch check-play "$tag-l" "$work/$tag-light.out"
    p1=$launched_pid
    sleep 1
    launch check-backend-sdl "$tag-h" "$work/$tag-heavy.out"
    p2=$launched_pid
  fi
  if wait_markers 2 60 "$since"; then
    result=pass
  else
    result=fail
    dump_pool
  fi
  finish_pid "$p1"
  finish_pid "$p2"
  echo "$result"
}

run_dead_holder() {
  local tag=$1 holder_pid p1 p2 since result waited child
  rm -f "$sb/ran.txt" "$work/holder-child.pid"
  env RISTAR_SLOT_POOL="$pool" python3 "$sb/tools/slot_pool.py" exclusive "$tag-holder" -- \
    bash -c "echo \$\$ > '$work/holder-child.pid'; exec sleep 120" >"$work/holder.out" 2>&1 &
  holder_pid=$!
  waited=0
  while ! grep -q '; running' "$work/holder.out" 2>/dev/null; do
    if ! kill -0 "$holder_pid" 2>/dev/null || [ "$waited" -ge 300 ]; then
      echo "FAIL: dead-holder holder never took the exclusive lock ($(cat "$work/holder.out" 2>/dev/null))"
      finish_pid "$holder_pid"
      echo fail
      return
    fi
    sleep 0.1
    waited=$((waited + 1))
  done
  launch check-backend-sdl "$tag-h" "$work/$tag-heavy.out"
  p1=$launched_pid
  launch check-play "$tag-l" "$work/$tag-light.out"
  p2=$launched_pid
  sleep 1
  since=$(date +%s)
  kill -9 "$holder_pid" 2>/dev/null || true
  wait "$holder_pid" 2>/dev/null || true
  if [ -s "$work/holder-child.pid" ]; then
    child=$(cat "$work/holder-child.pid")
    kill -9 "$child" 2>/dev/null || true
  fi
  if wait_markers 2 60 "$since"; then
    result=pass
  else
    result=fail
    dump_pool
  fi
  finish_pid "$p1"
  finish_pid "$p2"
  echo "$result"
}

r1=$(run_pair heavy-first pair1)
r2=$(run_pair light-first pair2)
r3=$(run_dead_holder pair3)
echo "case heavy-first: $r1"
echo "case light-first: $r2"
echo "case dead-holder: $r3"
if [ "$r1" = pass ] && [ "$r2" = pass ] && [ "$r3" = pass ]; then
  echo "PASS: control-display-lock heavy_first=ran light_first=ran dead_holder=ran"
  exit 0
fi
echo "FAIL: control-display-lock heavy_first=$r1 light_first=$r2 dead_holder=$r3"
exit 1
