#!/usr/bin/env python3
"""Black-box measurement behind docs/hw/psg_spec.md 4 and the two PSG vectors
that ./dev ym-compare classifies as audible.  The comparison tool samples the
reference's noise bits at a fixed phase (half a shift after its assumed edge)
and compares them with a model sequence.  Here our own native-rate render gives
the exact bit sequence, and the reference is sampled at every phase of the
shift period; a phase with zero mismatches means the two sequences are equal.
Writes only under --work."""

import argparse
import subprocess
from pathlib import Path

import numpy as np

REF_PERIOD = 1008
OUR_PERIOD = 240


def psg_writes(text):
    return [line for line in text.splitlines() if " psg " in line]


def shift_mclk(log_text):
    latch = 0
    period2 = 0
    control = 0
    for line in psg_writes(log_text):
        value = int(line.split()[2])
        if value & 0x80:
            latch = (value >> 4) & 7
            if latch == 4:
                period2 = (period2 & 0x3F0) | (value & 15)
            elif latch == 6:
                control = value & 7
        elif latch == 4:
            period2 = (period2 & 0x00F) | ((value & 0x3F) << 4)
        elif latch == 6:
            control = value & 7
    if control & 3 == 3:
        return 2 * max(period2, 1) * OUR_PERIOD
    return (32 << (control & 3)) * OUR_PERIOD


def our_bits(ours, shift):
    step = shift // OUR_PERIOD
    edges = np.flatnonzero(ours[1:] != ours[:-1]) + 1
    start = int(np.bincount(edges % step).argmax()) if edges.size else 0
    count = (len(ours) - start) // step - 2
    centres = start + np.arange(count) * step + step // 2
    levels = ours[centres]
    return (levels > np.median(levels)).astype(np.int8)


def ref_bits(ref, shift, phase):
    samples = shift / REF_PERIOD
    count = int(len(ref) / samples) - 2
    positions = (np.arange(count) + phase) * samples
    index = np.minimum(np.round(positions).astype(int), len(ref) - 1)
    window = 2001
    cumulative = np.cumsum(np.insert(ref.astype(np.float64), 0, 0))
    moving = (cumulative[window:] - cumulative[:-window]) / window
    local = np.interp(np.arange(len(ref)), np.arange(window // 2, len(ref) - window // 2), moving)
    return ((ref - local)[index] > 0).astype(np.int8)


def best_alignment(a, b):
    best = None
    for invert in (0, 1):
        candidate = b ^ invert
        for shift in range(-4, 5):
            x = a[shift:] if shift >= 0 else a[:shift]
            y = candidate[-shift:] if shift < 0 else candidate
            n = min(len(x), len(y)) - 8
            if n <= 0:
                continue
            mismatch = int(np.count_nonzero(x[:n] != y[:n]))
            if best is None or mismatch < best[0]:
                best = (mismatch, shift, n)
    return best


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ymref", required=True)
    ap.add_argument("--psgrender", required=True)
    ap.add_argument("--vectors", default="tests/ym_vectors")
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = Path(args.work)
    work.mkdir(parents=True, exist_ok=True)
    cases = []
    for name in ("psg_noise_white_fast", "psg_noise_white_mid", "psg_noise_white_slow",
                 "psg_periodic_noise", "psg_channel3_noise"):
        cases.append((name, (Path(args.vectors) / (name + ".log")).read_text()))
    ch3 = cases[-1][1]
    cases.append(("ch3_noise_tone_muted", ch3.replace("0 psg 208\n0 psg 0\n", "0 psg 223\n0 psg 15\n")))
    cases.append(("ch3_noise_period64_muted",
                  ch3.replace("0 psg 196\n0 psg 0\n", "0 psg 192\n0 psg 4\n")
                     .replace("0 psg 208\n0 psg 0\n", "0 psg 223\n0 psg 15\n")))
    for name, text in cases:
        log = work / (name + ".log")
        log.write_text(text)
        ref_raw, our_raw = work / (name + ".ref.raw"), work / (name + ".our.raw")
        subprocess.run([args.ymref, "--log", str(log), "--out", str(ref_raw),
                        "--chip-type", "enhanced"], check=True, capture_output=True)
        subprocess.run([args.psgrender, "--log", str(log), "--out", str(our_raw)],
                       check=True, capture_output=True)
        ref = np.fromfile(ref_raw, "<i2").reshape(-1, 2)[:, 0].astype(np.float64)
        ours = np.fromfile(our_raw, "<i2").astype(np.float64)
        shift = shift_mclk(text)
        mine = our_bits(ours, shift)
        results = []
        for k in range(16):
            phase = (k + 0.5) / 16
            mismatch, offset, n = best_alignment(ref_bits(ref, shift, phase), mine)
            results.append((mismatch, phase, offset, n))
        best = min(results)
        tool = [r for r in results if abs(r[1] - 0.53125) < 0.04][0]
        print("%-26s shift %5d mclk (%.2f reference samples): best phase %.3f mismatches %d/%d;"
              " near the tool's phase 0.5: %d; RMS ref %.0f ours %.0f"
              % (name, shift, shift / REF_PERIOD, best[1], best[0], best[3], tool[0],
                 float(np.sqrt(np.mean(ref ** 2))), float(np.sqrt(np.mean(ours ** 2)))))


if __name__ == "__main__":
    main()
