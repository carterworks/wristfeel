#!/usr/bin/env python3
"""Black-box measurement behind docs/hw/ym2612_spec.md 7.3: renders LFO PM
sweeps with the reference renderer and with tests/ym/ymrender and reports
whether they are sample-identical.  Writes only under --work."""

import argparse
import subprocess
from pathlib import Path

SAMPLE = 1008
HOLD = 1300 * SAMPLE


def setup(lines, t, part, ch, fnum, block, dt, mul, algo=7):
    def w(reg, val):
        nonlocal t
        lines.append("%d ym %d %d" % (t, 2 * part, reg))
        lines.append("%d ym %d %d" % (t + 40, 2 * part + 1, val))
        t += 100
    w(0xB0 + ch, algo)
    for slot in range(4):
        w(0x30 + 4 * slot + ch, (dt << 4) | mul)
        w(0x40 + 4 * slot + ch, 0 if slot == 0 else 127)
        w(0x50 + 4 * slot + ch, 31)
        w(0x60 + 4 * slot + ch, 0)
        w(0x70 + 4 * slot + ch, 0)
        w(0x80 + 4 * slot + ch, 15)
        w(0x90 + 4 * slot + ch, 0)
    w(0xA4 + ch, (block << 3) | (fnum >> 8))
    w(0xA0 + ch, fnum & 0xFF)
    return t


def sweep_log(fnum, block, dt, rate, special):
    lines = ["0 ym 0 34", "40 ym 1 %d" % (8 | rate)]
    t = 100
    if special:
        lines += ["%d ym 0 39" % t, "%d ym 1 64" % (t + 40)]
        t += 100
    t = setup(lines, t, 0, 2 if special else 0, fnum, block, dt, 1)
    ch = 2 if special else 0
    if special:
        for reg, f in ((0xAD, 0x7FF), (0xA9, 0x7FF), (0xAE, 0x2A5), (0xAA, 0x2A5),
                       (0xAC, 0x111), (0xA8, 0x111)):
            hi = reg in (0xAD, 0xAE, 0xAC)
            val = ((block << 3) | (f >> 8)) if hi else (f & 0xFF)
            lines += ["%d ym 0 %d" % (t, reg), "%d ym 1 %d" % (t + 40, val)]
            t += 100
        lines += ["%d ym 0 %d" % (t, 0x44 + ch), "%d ym 1 0" % (t + 40)]
        t += 100
    lines += ["%d ym 0 40" % t, "%d ym 1 %d" % (t + 40, 0xF0 | ch)]
    t = 4000 * SAMPLE // 1000 * 1000
    for pms in range(8):
        lines += ["%d ym 0 %d" % (t, 0xB4 + ch), "%d ym 1 %d" % (t + 40, 0xC0 | pms)]
        t += HOLD
    lines.append("end %d" % t)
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
    for fnum in (0x7FF, 0x555, 0x2AA, 0x400, 0x0F0, 0x123, 0x010, 0x6C3):
        for block, dt in ((0, 0), (3, 5), (7, 3)):
            cases.append((fnum, block, dt, 7, False))
    cases += [(0x43A, 4, 0, rate, False) for rate in range(7)]
    cases += [(0x7FF, 7, 2, 7, True), (0x3FF, 2, 6, 6, True)]
    exact = 0
    for fnum, block, dt, rate, special in cases:
        name = "pm_%03x_b%d_dt%d_r%d%s" % (fnum, block, dt, rate, "_ch3" if special else "")
        log = work / (name + ".log")
        log.write_text(sweep_log(fnum, block, dt, rate, special))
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
        print("%-28s %s samples=%d first_diff=%s" % (name, "exact" if same else "DIFF",
                                                     len(a) // 4, first))
    print("lfo-pm sweep: %d of %d logs sample-identical (%s)" % (exact, len(cases), args.chip_type))


if __name__ == "__main__":
    main()
