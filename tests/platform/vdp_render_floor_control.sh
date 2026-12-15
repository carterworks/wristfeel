#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
binary="$root/build/tests/vdp_render_test"
ref="$root/build/ref/render"
work="$root/build/work/vdp-ratchet"
mkdir -p "$work"

floor_a="$work/floor_a.txt"
floor_b="$work/floor_b.txt"
floor_c="$work/floor_c.txt"
printf '181\n' >"$floor_a"
rm -f "$floor_b"
printf '180\n' >"$floor_c"

run_case() {
  case_name="$1"
  floor_file="$2"
  expected_rc="$3"
  expected_last="$4"
  set +e
  output="$("$binary" "$ref" --floor "$floor_file" 2>&1)"
  rc=$?
  set -e
  last="$(printf '%s\n' "$output" | tail -n 1)"
  if [ "$rc" != "$expected_rc" ]; then
    echo "FAIL: check-vdp-render-control case=$case_name exit=$rc last=$last"
    exit 1
  fi
  if [ "$last" != "$expected_last" ]; then
    echo "FAIL: check-vdp-render-control case=$case_name last=$last"
    exit 1
  fi
  echo "control case $case_name: $last"
}

run_case a "$floor_a" 1 "FAIL: check-vdp-render exact=180/180 below floor=181"
run_case b "$floor_b" 1 "FAIL: check-vdp-render floor file $floor_b missing"
run_case c "$floor_c" 0 "PASS: check-vdp-render exact=180/180 floor=180"
echo "PASS: check-vdp-render-control cases=3"
