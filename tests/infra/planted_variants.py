#!/usr/bin/env python3
"""Planted faults for control-display-lock: an outer-share dev whose two
exclusive waiters block each other, and a pool that keeps a killed holder's
share."""

import sys
from pathlib import Path

DISPLAY_LOCK_DEV = """#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
target=$1
exec python3 "$root/tools/slot_pool.py" hold 1 1000 "$target" -- \\
  make --no-print-directory -C "$root" "$@"
"""


def write_display_lock_dev(dest):
    dest.write_text(DISPLAY_LOCK_DEV, encoding="utf-8")
    dest.chmod(0o755)


def write_pool_keeps_dead_share(src, dest):
    text = src.read_text(encoding="utf-8")
    old = (
        "            pid, _, start = owner.partition(\":\")\n"
        "            if _start_time(int(pid)) != start:\n"
        "                continue\n"
        "            rows.append("
    )
    new = (
        "            pid, _, start = owner.partition(\":\")\n"
        "            rows.append("
    )
    if old not in text:
        raise SystemExit("planted_variants: slot_pool dead-holder filter not found")
    dest.write_text(text.replace(old, new, 1), encoding="utf-8")
    dest.chmod(0o755)


def main(argv):
    if len(argv) == 2 and argv[0] == "display-lock-dev":
        write_display_lock_dev(Path(argv[1]))
        return 0
    if len(argv) == 3 and argv[0] == "pool-keeps-dead-share":
        write_pool_keeps_dead_share(Path(argv[1]), Path(argv[2]))
        return 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
