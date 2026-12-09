#!/usr/bin/env python3
"""Compare the per-frame hashes of two run directories."""
import argparse
from pathlib import Path

COLUMNS = ("fb", "ram", "vram", "cram", "vsram", "regs")


def load_hashes(path):
    frames = {}
    with open(path, "r", encoding="utf-8") as source:
        for line in source:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            fields = line.split()
            if len(fields) != len(COLUMNS) + 1:
                raise ValueError(f"{path}: bad hashes line {line!r}")
            frames[int(fields[0])] = tuple(value.lower() for value in fields[1:])
    return frames


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("a", type=Path)
    parser.add_argument("b", type=Path)
    parser.add_argument("--require", default="",
                        help="comma-separated columns that must be equal")
    parser.add_argument("--shift", type=int, default=0,
                        help="compare frame i of A with frame i+shift of B")
    parser.add_argument("--max-frames", type=int, default=None,
                        help="ignore frames at or above this number")
    parser.add_argument("--name", default=None)
    args = parser.parse_args()
    args.required = [column for column in args.require.split(",") if column]
    unknown = [column for column in args.required if column not in COLUMNS]
    if unknown:
        parser.error(f"unknown column(s): {', '.join(unknown)}")
    if args.name is None:
        args.name = f"{args.a.name}-vs-{args.b.name}"
    return args


def compare(a, b, shift, max_frames):
    compared = []
    for frame in sorted(a):
        other = frame + shift
        if other not in b:
            continue
        if max_frames is not None and (frame >= max_frames or other >= max_frames):
            continue
        compared.append((frame, other))
    return compared


def main():
    args = parse_args()
    try:
        a = load_hashes(args.a / "hashes.txt")
        b = load_hashes(args.b / "hashes.txt")
    except (OSError, ValueError) as error:
        print(f"FAIL: compare {args.name} {error}")
        return 1

    pairs = compare(a, b, args.shift, args.max_frames)
    stats = {}
    for index, column in enumerate(COLUMNS):
        equal = 0
        first_diff = "-"
        for frame, other in pairs:
            if a[frame][index] == b[other][index]:
                equal += 1
            elif first_diff == "-":
                first_diff = str(frame)
        stats[column] = (equal, first_diff)

    for column in COLUMNS:
        equal, first_diff = stats[column]
        print(f"{column}: compared={len(pairs)} equal={equal} first_diff={first_diff}")

    if not pairs:
        print(f"FAIL: compare {args.name} no frames to compare")
        return 1

    differing = [column for column in args.required
                 if stats[column][0] != len(pairs)]
    if differing:
        print(f"FAIL: compare {args.name} {','.join(differing)}")
        return 1
    print(f"PASS: compare {args.name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
