#!/usr/bin/env python3
"""Black-box measurement behind docs/hw/ym2612_spec.md 3.6: each SSG-EG shape
from a fresh key-on, with key-off and release, rendered by the reference
renderer and by tests/ym/ymrender.  Writes only under --work."""

import argparse
import subprocess
from pathlib import Path

SAMPLE = 1008


def shape_log(shape, ar, dr, sr, sl, rr, tl, change_to=None):
    lines = []
    t = 0

    def w(reg, val):
        nonlocal t
        lines.append("%d ym 0 %d" % (t, reg))
        lines.append("%d ym 1 %d" % (t + 40, val))
        t += 100

    w(0xB0, 7)
    for slot in range(4):
        w(0x30 + 4 * slot, 1)
        w(0x40 + 4 * slot, tl if slot == 0 else 127)
        w(0x50 + 4 * slot, ar)
        w(0x60 + 4 * slot, dr)
        w(0x70 + 4 * slot, sr)
        w(0x80 + 4 * slot, (sl << 4) | rr)
        w(0x90 + 4 * slot, shape if slot == 0 else 0)
    w(0xA4, (4 << 3) | 4)
    w(0xA0, 58)
    t = 1000 * SAMPLE
    lines += ["%d ym 0 40" % t, "%d ym 1 %d" % (t + 40, 0x10)]
    if change_to is not None:
        t = 9000 * SAMPLE
        lines += ["%d ym 0 %d" % (t, 0x90), "%d ym 1 %d" % (t + 40, change_to)]
    t = 20000 * SAMPLE
    lines += ["%d ym 0 40" % t, "%d ym 1 0" % (t + 40)]
    lines.append("end %d" % (30000 * SAMPLE))
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ymref", required=True)
    ap.add_argument("--ymrender", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--chip-type", default="enhanced")
    args = ap.parse_args()
    work = Path(args.work)
    work.mkdir(parents=True, exist_ok=True)
    cases = []
    for shape in range(8, 16):
        cases.append(("shape%x_ar31" % shape, shape_log(shape, 31, 6, 4, 0, 3, 0)))
        cases.append(("shape%x_ar20" % shape, shape_log(shape, 20, 10, 8, 4, 5, 10)))
    for a, b in ((0xB, 0xC), (0x9, 0xD), (0xC, 0x8), (0xF, 0x9), (0xA, 0xE)):
        cases.append(("switch%x_to_%x" % (a, b), shape_log(a, 31, 6, 4, 0, 3, 0, b)))
    exact = 0
    for name, text in cases:
        log = work / (name + ".log")
        log.write_text(text)
        ref, ours = work / (name + ".ref.raw"), work / (name + ".our.raw")
        cmd = [args.ymref, "--log", str(log), "--out", str(ref)]
        if args.chip_type != "discrete":
            cmd += ["--chip-type", args.chip_type]
        subprocess.run(cmd, check=True, capture_output=True)
        subprocess.run([args.ymrender, "--log", str(log), "--out", str(ours)],
                       check=True, capture_output=True)
        a, b = ref.read_bytes(), ours.read_bytes()
        same = a == b
        exact += same
        first = "-"
        if not same:
            first = next((i // 4 for i in range(0, min(len(a), len(b)), 4)
                          if a[i:i + 4] != b[i:i + 4]), min(len(a), len(b)) // 4)
        print("%-20s %s first_diff=%s" % (name, "exact" if same else "DIFF", first))
    print("ssg-eg: %d of %d logs sample-identical (%s)" % (exact, len(cases), args.chip_type))


if __name__ == "__main__":
    main()
