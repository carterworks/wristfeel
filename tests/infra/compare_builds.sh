#!/usr/bin/env bash
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

if [ $# -ne 1 ]; then
  echo "FAIL: compare-builds same_tree=no reason=usage"
  exit 1
fi
if ! other="$(cd "$1" 2>/dev/null && pwd)"; then
  echo "FAIL: compare-builds same_tree=no reason=missing_other"
  exit 1
fi

diff_paths=()
check_path() {
  local path="$1"
  local left="$root/$path"
  local right="$other/$path"
  if [ ! -e "$left" ] && [ ! -e "$right" ]; then
    return
  fi
  if [ ! -e "$left" ] || [ ! -e "$right" ]; then
    diff_paths+=("$path")
    return
  fi
  if [ -d "$left" ] || [ -d "$right" ]; then
    if [ ! -d "$left" ] || [ ! -d "$right" ]; then
      diff_paths+=("$path")
      return
    fi
    if ! diff -rq -x __pycache__ -x '*.pyc' "$left" "$right" >/dev/null 2>&1; then
      diff_paths+=("$path")
    fi
    return
  fi
  if ! cmp -s "$left" "$right"; then
    diff_paths+=("$path")
  fi
}

for path in src tools db mk; do
  check_path "$path"
done
for path in Makefile dev flake.nix flake.lock rom/ristar.md; do
  check_path "$path"
done

if [ "${#diff_paths[@]}" -gt 0 ]; then
  echo "FAIL: compare-builds same_tree=no differs=$(IFS=,; printf '%s' "${diff_paths[*]}")"
  exit 1
fi

binaries=(build/ristar build/ristar-headless build/ristar-trace build/ristar-trace-defer \
  build/ristar-decomp build/ristar-decomp-headless build/ristar-decomp-trace build/ristar-decomp-trace-defer \
  build/oracle/refemu build/oracle/rig)
names=(ristar ristar-headless ristar-trace ristar-trace-defer ristar-decomp ristar-decomp-headless ristar-decomp-trace ristar-decomp-trace-defer refemu rig)
equal=0
differing=()
for i in "${!binaries[@]}"; do
  name="${names[$i]}"
  left="$root/${binaries[$i]}"
  right="$other/${binaries[$i]}"
  if [ -f "$left" ]; then
    left_size="$(stat -c %s "$left")"
    left_sha="$(sha256sum "$left" | cut -d' ' -f1)"
  else
    left_size="missing"
    left_sha="missing"
  fi
  if [ -f "$right" ]; then
    right_size="$(stat -c %s "$right")"
    right_sha="$(sha256sum "$right" | cut -d' ' -f1)"
  else
    right_size="missing"
    right_sha="missing"
  fi
  if [ "$left_size" != "missing" ] && [ "$right_size" != "missing" ] &&
    [ "$left_size" = "$right_size" ] && [ "$left_sha" = "$right_sha" ]; then
    verdict=equal
    equal=$((equal + 1))
  else
    verdict=differs
    differing+=("$name")
  fi
  echo "$name size_self=$left_size sha256_self=$left_sha size_other=$right_size sha256_other=$right_sha $verdict"
done

if [ "$equal" -eq 10 ]; then
  echo "PASS: compare-builds same_tree=yes equal=10/10"
  exit 0
fi
echo "FAIL: compare-builds same_tree=yes equal=$equal/10 differs=$(IFS=,; printf '%s' "${differing[*]}")"
exit 1
