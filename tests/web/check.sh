#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
native=$root/build/ristar-headless
rom=$root/rom/ristar.md
runs=$root/build/web-run/web-check
shots=$root/build/web/shots

fail() {
  echo "FAIL: web-check $*"
  exit 1
}

[ -x "$native" ] || fail "missing native binary $native (the shared build tree has no current build)"
[ -f "$rom" ] || fail "missing ROM $rom"
[ -f "$root/build/site/index.html" ] || fail "missing build/site/index.html (run ./dev web-build)"
[ -f "$root/build/site/ristar-web.js" ] || fail "missing browser module (run ./dev web-build)"

rm -rf "$runs"
mkdir -p "$runs" "$shots"

native_idle=$runs/native-idle
native_level=$runs/native-level1
"$native" --rom "$rom" --movie "$root/movies/idle.txt" --frames 1600 --out "$native_idle" \
  || fail "native idle run failed"
"$native" --rom "$rom" --movie "$root/movies/level1.txt" --frames 2100 --out "$native_level" \
  || fail "native level1 run failed"

smoke_log=$runs/smoke.log
if ! MOVIE=idle FRAMES=300 bash "$root/tests/web/smoke.sh" >"$smoke_log" 2>&1; then
  cat "$smoke_log"
  fail "web-smoke failed"
fi
tail -2 "$smoke_log"

server_pids=()
trap 'kill "${server_pids[@]}" 2>/dev/null || true' EXIT

# Starts web_serve.py with the given options and sets $port.
serve() {
  local log=$runs/$1
  shift
  WEB_SERVE_QUIET=1 python3 "$root/tools/web_serve.py" --port 0 "$@" >"$log" 2>&1 &
  server_pids+=("$!")
  port=
  for _ in $(seq 1 100); do
    port=$(awk '/^PORT /{print $2; exit}' "$log" 2>/dev/null || true)
    [ -n "$port" ] && return
    sleep 0.1
  done
  cat "$log"
  fail "web-serve did not report a port"
}

serve server.log --test-rom

set +e
node "$root/tests/web/browser_check.mjs" \
  --port "$port" --shots "$shots" \
  --rom-file "$rom" \
  --native-idle "$native_idle/hashes.txt" \
  --native-level "$native_level/hashes.txt" >"$runs/browser.log" 2>&1
browser_status=$?
set -e
cat "$runs/browser.log"
[ "$browser_status" -eq 0 ] || fail "headless browser check failed (see $runs/browser.log)"

idle=$(awk -F= '$1 == "idle600" { print $2 }' "$runs/browser.log" | tail -1)
level=$(awk -F= '$1 == "level1_1400" { print $2 }' "$runs/browser.log" | tail -1)
fps=$(awk -F= '$1 == "fps" { print $2 }' "$runs/browser.log" | tail -1)
journey=$(sed -n "s/^journey //p" "$runs/browser.log" | tail -1)
keyboard=$(awk -F= '$1 == "keyboard" { print $2 }' "$runs/browser.log" | tail -1)

[ "$idle" = "equal" ] || fail "idle600 hashes differ from the native build"
[ "$level" = "equal" ] || fail "level1_1400 hashes differ from the native build"
[ "$keyboard" = "1" ] || fail "real DOM ArrowRight never reached the game worker"
[ -n "$journey" ] || fail "the player journey did not finish"
[ -s "$shots/title.png" ] || fail "missing build/web/shots/title.png"
[ -s "$shots/title-screen.png" ] || fail "missing build/web/shots/title-screen.png"
[ -s "$shots/level1.png" ] || fail "missing build/web/shots/level1.png"

serve plain-server.log --plain-host
node "$root/tests/web/browser_check.mjs" --port "$port" --shots "$runs" --journey-only 1 \
  --rom-file "$rom" >"$runs/plain-host.log" 2>&1 || {
  cat "$runs/plain-host.log"
  fail "the player journey failed on a host without the isolation headers"
}
grep '^journey' "$runs/plain-host.log"

echo "PASS: web-check idle600=$idle level1_1400=$level fps=$fps $journey plain_host=played"
