#!/usr/bin/env bash
# Plays the page in a headless Chromium: the same frames as the native game, then what a player does.
set -euo pipefail
cd "$(dirname "$0")/../.."
run=build/run/web
rm -rf "$run"
mkdir -p "$run"
trap 'kill $(jobs -p) 2>/dev/null || true' EXIT

build/cargo/release/ristar-dev serve --port 0 --test-rom > "$run/isolated.url" &
build/cargo/release/ristar-dev serve --port 0 --plain-host > "$run/plain.url" &
for movie in "idle 900" "level1 2000"; do
  set -- $movie
  build/ristar-headless --rom rom/ristar.md --movie "movies/$1.txt" --frames "$2" --out "$run/$1" > /dev/null
done

checks=()
check() {
  node tests/web/browser_check.mjs "$1" "$(cat "$run/$2.url")" "$PWD/rom/ristar.md" "$run" &
  checks+=($!)
}
check game isolated
check player isolated
check player plain
for pid in "${checks[@]}"; do
  wait "$pid" || { echo "FAIL: web"; exit 1; }
done
echo "PASS: web, screenshots in $run"
