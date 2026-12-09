#!/usr/bin/env bash
# check_game_objects.sh passes a GNU nm style "--" before the file; llvm-nm 22
# rejects it ("unknown argument '--'"), so drop that one marker and exec the tool.
set -euo pipefail
args=()
seen_marker=
for arg in "$@"; do
  if [ -z "$seen_marker" ] && [ "$arg" = "--" ]; then
    seen_marker=1
    continue
  fi
  args+=("$arg")
done
exec llvm-nm "${args[@]}"
