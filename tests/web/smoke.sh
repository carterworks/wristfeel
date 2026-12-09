#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
movie=${MOVIE:-idle}
frames=${FRAMES:-300}

native_bin=$root/build/ristar-headless
wasm_js=$root/build/web/ristar-headless.js
rom=$root/rom/ristar.md
movie_file=$root/movies/$movie.txt
runs=$root/build/web-run

fail() {
  echo "FAIL: web-smoke $*"
  exit 1
}

[ -x "$native_bin" ] || fail "missing native binary $native_bin (run ./dev build)"
[ -f "$wasm_js" ] || fail "missing wasm build $wasm_js (run ./dev web-build)"
[ -f "$rom" ] || fail "missing ROM $rom"
[ -f "$movie_file" ] || fail "missing movie $movie_file"

native_out=$runs/native-$movie-$frames
wasm_out=$runs/wasm-$movie-$frames
mkdir -p "$runs"
rm -rf "$native_out" "$wasm_out"

start=$(date +%s.%N)
"$native_bin" --rom "$rom" --movie "$movie_file" --frames "$frames" --out "$native_out"
end=$(date +%s.%N)
native_seconds=$(awk -v start="$start" -v end="$end" 'BEGIN { printf "%.3f", end - start }')

start=$(date +%s.%N)
node "$wasm_js" --rom "$rom" --movie "$movie_file" --frames "$frames" --out "$wasm_out"
end=$(date +%s.%N)
wasm_seconds=$(awk -v start="$start" -v end="$end" 'BEGIN { printf "%.3f", end - start }')

[ -f "$native_out/hashes.txt" ] || fail "native run wrote no hashes.txt"
[ -f "$wasm_out/hashes.txt" ] || fail "wasm run wrote no hashes.txt"

set +e
report=$(python3 "$root/tools/compare_runs.py" "$native_out" "$wasm_out" --name "web-$movie-$frames" 2>&1)
status=$?
set -e
printf '%s\n' "$report"
if [ "$status" -ne 0 ]; then
  fail "movie=$movie frames=$frames native and wasm hashes differ"
fi

echo "native_seconds=$native_seconds wasm_seconds=$wasm_seconds"
echo "PASS: web-smoke movie=$movie frames=$frames"
