#!/usr/bin/env bash
# tests/hand.sh [FILE...]: the rules of tests/hand.query. tests/ast-grep has those about macros.
set -euo pipefail
[ $# -gt 0 ] || set -- src/game/hand/*.c

query() {
  local found matchers
  matchers=$(grep -c '^match' tests/hand.query)
  found=$(clang-query -f tests/hand.query "$@" -- -std=c11 -Isrc/platform -Ibuild/lint 2>&1)
  # Every matcher must have run and found nothing: a rule that does not parse prints no count.
  [ "$(grep -c '^0 matches\.$' <<< "$found")" -eq "$matchers" ] && ! grep -q 'error:' <<< "$found" && return
  grep -vE '^(0 matches\.)?$' <<< "$found" | grep -v 'Processing file'
  return 1
}
export -f query

printf '%s\0' "$@" | xargs -0 -P "$(nproc)" -n 32 bash -c 'query "$@"' _ || { echo "FAIL: hand"; exit 1; }
echo "PASS: hand, $# files"
