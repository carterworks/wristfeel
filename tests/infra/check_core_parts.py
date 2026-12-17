#!/usr/bin/env python3
"""check-core-selection's partition guard: the union of the nine core part files
must be exactly tests/infra/core_segments.txt, with no segment missing, extra or
counted twice."""

import argparse
import collections
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def read_segments(path):
    segments = []
    for number, line in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        text = line.split("#", 1)[0].strip()
        if not text:
            continue
        fields = text.split()
        if len(fields) != 3:
            raise SystemExit(f"FAIL: check-core-selection {path}:{number}: want MOVIE CONFIG FRAMES")
        segments.append((fields[0], fields[1], int(fields[2])))
    return segments


def label(segment):
    return f"{segment[0]} {segment[1]} {segment[2]}"


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--core", default=str(ROOT / "tests" / "infra" / "core_segments.txt"))
    parser.add_argument("--parts-dir", default=str(ROOT / "tests" / "infra"))
    args = parser.parse_args(argv)
    core = read_segments(args.core)
    parts = sorted(Path(args.parts_dir).glob("core_segments_smoke_*.txt"))
    parts = [path for path in parts if path.name != "core_segments_smoke_sample.txt"]
    if not parts:
        print(f"FAIL: check-core-selection no core part files under {args.parts_dir}")
        return 1
    counts = collections.Counter()
    for path in parts:
        counts.update(read_segments(path))
    core_set, part_set = set(core), set(counts)
    missing = sorted(core_set - part_set)
    extra = sorted(part_set - core_set)
    duplicate = sorted(segment for segment, count in counts.items() if count > 1)
    if missing or extra or duplicate:
        print("FAIL: check-core-selection core parts differ from core_segments.txt: "
              f"missing=[{', '.join(label(s) for s in missing) or '-'}] "
              f"extra=[{', '.join(label(s) for s in extra) or '-'}] "
              f"duplicate=[{', '.join(f'{label(s)} x{counts[s]}' for s in duplicate) or '-'}]")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
