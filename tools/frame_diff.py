#!/usr/bin/env python3
"""Compare two PPM frames and optionally write a side-by-side difference image."""
import argparse

import numpy as np
from PIL import Image


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("a")
    parser.add_argument("b")
    parser.add_argument("out", nargs="?")
    return parser.parse_args()


def load(path):
    with Image.open(path) as image:
        return np.asarray(image.convert("RGB"))


def pad(image, height, width):
    canvas = np.zeros((height, width, 3), dtype=np.uint8)
    canvas[:image.shape[0], :image.shape[1]] = image
    return canvas


def main():
    args = parse_args()
    a = load(args.a)
    b = load(args.b)
    height_a, width_a = a.shape[:2]
    height_b, width_b = b.shape[:2]
    height = max(height_a, height_b)
    width = max(width_a, width_b)

    padded_a = pad(a, height, width)
    padded_b = pad(b, height, width)
    valid_a = np.zeros((height, width), dtype=bool)
    valid_a[:height_a, :width_a] = True
    valid_b = np.zeros((height, width), dtype=bool)
    valid_b[:height_b, :width_b] = True
    differs = (padded_a != padded_b).any(axis=2) | (valid_a != valid_b)

    differing = int(differs.sum())
    print(f"size_a={width_a}x{height_a} size_b={width_b}x{height_b} "
          f"differing_pixels={differing} total={width_a * height_a}")

    if args.out:
        mask = np.repeat(differs[:, :, None], 3, axis=2).astype(np.uint8) * 255
        Image.fromarray(np.concatenate((padded_a, padded_b, mask), axis=1)).save(args.out)

    if differing:
        print(f"FAIL: frame_diff {differing} pixels differ")
        return 1
    print("PASS: frame_diff identical")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
