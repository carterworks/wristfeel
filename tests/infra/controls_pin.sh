#!/usr/bin/env bash
# check-pin-controls: in scratch copies of db/ and a scratch build directory,
# remove each trap's fix, re-translate and build the headless game there, and
# replay only the pin's movie/configuration/frames expecting the unknown target.
set -uo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
work=$root/build/work/pin-controls
pins_file=$root/tests/infra/pinned.txt
controls=0
failed=0

rm -rf "$work"
mkdir -p "$work"

fail_control() {
  echo "FAIL: check-pin-controls $*"
  exit 1
}

heavy_guard() {
  local attempt=0 load
  while :; do
    echo "uptime: $(uptime)"
    load=$(cut -d' ' -f1 /proc/loadavg)
    if awk -v l="$load" 'BEGIN{exit !(l <= 8)}'; then
      return 0
    fi
    attempt=$((attempt + 1))
    if [ "$attempt" -gt 6 ]; then
      echo "pin-controls: load still above 8 after 6 waits; continuing"
      return 0
    fi
    sleep 600
  done
}

run_pin() {
  local movie=$1 config=$2 frames=$3
  local trap_edge=$4 site_line=$5 expected=$6
  local dir=$work/$movie-$config
  local db=$dir/db build=$dir/build out=$dir/run
  local build_rel="build/work/pin-controls/$movie-$config/build"
  local started total_started translate_seconds build_seconds run_seconds
  mkdir -p "$dir"
  cp -r "$root/db" "$db"
  python3 - "$db/indirect.txt" "$db/indirect_sites.txt" "$trap_edge" "$site_line" <<'EOF'
import sys
from pathlib import Path
indirect = Path(sys.argv[1])
sites = Path(sys.argv[2])
edge = sys.argv[3]
site_prefix = sys.argv[4]
lines = indirect.read_text(encoding="utf-8").splitlines(keepends=True)
kept = [line for line in lines if line.strip() != edge]
if len(kept) != len(lines) - 1:
    raise SystemExit(f"expected one {edge!r} line, removed {len(lines) - len(kept)}")
indirect.write_text("".join(kept), encoding="utf-8")
lines = sites.read_text(encoding="utf-8").splitlines(keepends=True)
kept = [line for line in lines if not line.startswith(site_prefix + " ")]
if len(kept) != len(lines) - 1:
    raise SystemExit(f"expected one {site_prefix!r} line, removed {len(lines) - len(kept)}")
sites.write_text("".join(kept), encoding="utf-8")
EOF
  [ $? -eq 0 ] || fail_control "could not remove $trap_edge / $site_line in scratch db"
  total_started=$(date +%s)
  started=$(date +%s)
  heavy_guard
  (cd "$root" && python3 tools/ramcode.py --rom rom/ristar.md --list db/ramcode.txt \
    --out-dir "$build_rel/gen" &&
    python3 tools/translate.py --rom rom/ristar.md --db "$db" --out "$build/gen" \
      --segment "FF9000:$build_rel/gen/ramcode_ff9000.bin:ff9000" \
      --replacements src/game/replacements.txt --no-hand) >"$dir/translate.log" 2>&1 ||
    fail_control "$movie $config translation failed: $(tail -n 2 "$dir/translate.log" | tr '\n' ' ')"
  translate_seconds=$(( $(date +%s) - started ))
  started=$(date +%s)
  heavy_guard
  (cd "$root" && make --no-print-directory -C "$root" BUILD="$build_rel" JOBS=4 \
    "$build_rel/ristar-headless") >"$dir/build.log" 2>&1 ||
    fail_control "$movie $config build failed: $(tail -n 2 "$dir/build.log" | tr '\n' ' ')"
  build_seconds=$(( $(date +%s) - started ))
  started=$(date +%s)
  rm -rf "$out"
  local -a config_args=()
  if [ "$config" = held ]; then
    config_args=(--z80-held)
  fi
  heavy_guard
  (cd "$root" && "$root/$build_rel/ristar-headless" --rom rom/ristar.md \
    --movie "movies/$movie.txt" --frames "$frames" "${config_args[@]}" --out "$out") \
    >"$dir/run.out" 2>"$dir/run.err"
  local rc=$?
  run_seconds=$(( $(date +%s) - started ))
  local total_seconds=$(( $(date +%s) - total_started ))
  local trap_line
  trap_line=$(grep -m1 '^UNKNOWN TARGET ' "$dir/run.err" || true)
  if [ "$rc" -eq 0 ] || [ "$trap_line" != "$expected" ]; then
    fail_control "pin $movie $config $frames expected exit!=0 and \"$expected\", got rc=$rc line=\"$trap_line\""
  fi
  controls=$((controls + 1))
  echo "pin $controls $movie $config $frames: FAIL line=\"$trap_line\" seconds=$total_seconds translate=$translate_seconds build=$build_seconds run=$run_seconds"
}

if grep -q '^time_attack held 3000 ' "$pins_file"; then
  run_pin time_attack held 3000 "j 004982 0049B2" "const 004982 0049B2" \
    "UNKNOWN TARGET 0049B2 from 004982 kind j"
else
  fail_control "time_attack held 3000 pin missing"
fi
if grep -q '^time_attack sound 3000 ' "$pins_file"; then
  run_pin time_attack sound 3000 "j 004982 0049B2" "const 004982 0049B2" \
    "UNKNOWN TARGET 0049B2 from 004982 kind j"
else
  fail_control "time_attack sound 3000 pin missing"
fi
if grep -q '^idle sound 20100 .*trap-only-beyond' "$pins_file"; then
  run_pin idle sound 20100 "j 03467C 03469C" "table 03467C bra 034690" \
    "UNKNOWN TARGET 03469C from 03467C kind j"
else
  fail_control "idle sound 20100 pin missing its marker"
fi

if [ "$failed" -gt 0 ]; then
  echo "FAIL: check-pin-controls pins=$controls/3 failed=$failed"
  exit 1
fi
echo "PASS: check-pin-controls pins=$controls/3"
