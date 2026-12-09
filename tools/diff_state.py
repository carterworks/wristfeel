#!/usr/bin/env python3
"""Report the differences between two machine state files."""
import argparse
import struct

SECTIONS = (
    ("ram", 65536),
    ("vram", 65536),
    ("cram", 128),
    ("vsram", 80),
    ("regs", 24),
    ("cpu", 72),
)
STATE_SIZE = sum(size for _, size in SECTIONS)
REGISTERS = tuple(f"d{i}" for i in range(8)) + tuple(f"a{i}" for i in range(8)) + ("pc", "sr")
RAM_BASE = 0xFF0000


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("x")
    parser.add_argument("y")
    parser.add_argument("--limit", type=int, default=16)
    return parser.parse_args()


def byte_diffs(x, y, base, width, limit):
    offsets = [index for index in range(len(x)) if x[index] != y[index]]
    lines = [f"  0x{base + index:0{width}x}: {x[index]:02x} != {y[index]:02x}"
             for index in offsets[:limit]]
    return len(offsets), lines


def register_diffs(x, y, limit):
    differing = 0
    lines = []
    for index, name in enumerate(REGISTERS):
        left = struct.unpack_from(">I", x, index * 4)[0]
        right = struct.unpack_from(">I", y, index * 4)[0]
        if left == right:
            continue
        differing += sum(1 for a, b in zip(
            struct.pack(">I", left), struct.pack(">I", right)) if a != b)
        if len(lines) < limit:
            lines.append(f"  {name}: {left:08x} != {right:08x}")
    return differing, lines


def main():
    args = parse_args()
    try:
        with open(args.x, "rb") as source:
            x = source.read()
        with open(args.y, "rb") as source:
            y = source.read()
    except OSError as error:
        print(f"FAIL: diff_state {error}")
        return 1
    if len(x) != STATE_SIZE or len(y) != STATE_SIZE:
        print(f"diff_state: sizes {len(x)} and {len(y)}, expected {STATE_SIZE}")
        print("FAIL: diff_state bad size")
        return 1

    total = 0
    offset = 0
    for name, size in SECTIONS:
        left = x[offset:offset + size]
        right = y[offset:offset + size]
        if name == "cpu":
            differing, lines = register_diffs(left, right, args.limit)
        elif name == "ram":
            differing, lines = byte_diffs(left, right, RAM_BASE, 6, args.limit)
        else:
            differing, lines = byte_diffs(left, right, 0, 4, args.limit)
        print(f"{name}: {differing} differing bytes")
        for line in lines:
            print(line)
        total += differing
        offset += size

    if total:
        print(f"FAIL: diff_state {total} bytes differ")
        return 1
    print("PASS: diff_state identical")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
