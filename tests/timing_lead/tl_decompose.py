"""Split every change of the lead into an instruction-cost part and a refresh part.

For an aligned step (reference record i -> i+1, game record j -> j+1):
  reference cost  c = t_ref[i+1] - (t_ref[i] + 14 * charged_ref[i])
  game cost       d = t_game[j+1] - t_game[j] - 14 * charged_game[j+1]
  lead change     = (c - d) + 14 * (charged_ref[i+1] - charged_game[j+1])
The reference record is written before its refresh charge, the game record after, so
the game's charges are reconstructed with the platform's rule (deadline = start + 896,
charged at the first record at or past the deadline).
"""

import collections
import re
import sys

import numpy as np

from tl_dis import load_rom, text

FRAME_MCLK = 896040
LINE_MCLK = 3420
PERIOD = 896
HANDLERS = {0x004284: "irq6 entry", 0xFFEA70: "irq4 entry"}


def game_refresh(gt):
    charged = np.zeros(len(gt), dtype=bool)
    deadline = (784462 // PERIOD + 1) * PERIOD
    for j, t in enumerate(gt.tolist()):
        if t - 14 >= deadline:
            charged[j] = True
            deadline = t - 14 + PERIOD
    return charged


def form(rom, pc, cache):
    if pc in cache:
        return cache[pc]
    if pc >= len(rom):
        cache[pc] = "ram code"
        return cache[pc]
    _, s = text(rom, pc)
    s = re.sub(r"\$[0-9A-F]+", "N", s)
    s = re.sub(r"\b[da][0-7]\b", lambda m: m.group(0)[0] + "n", s)
    cache[pc] = s
    return s


def step_table(d, rom, t_lo, t_hi, game_name="game"):
    """Per instruction form: occurrences and the counter of cost differences."""
    ref = np.load(f"{d}/ref.npz")
    game = np.load(f"{d}/{game_name}.npz")
    al = np.load(f"{d}/align_{game_name}.npz")
    rpc, rt, rch, rskip = ref["pc"], ref["t"], ref["refresh"], ref["skip"]
    gt = game["t"]
    gch = game_refresh(gt)
    ri, gj, lead = al["ri"], al["gj"], al["lead"]
    sel = np.nonzero((rt[ri] >= t_lo) & (rt[ri] < t_hi))[0]
    forms = collections.defaultdict(collections.Counter)
    firsts = {}
    cache = {}
    for k in sel[:-1].tolist():
        i, j = int(ri[k]), int(gj[k])
        i2, j2 = int(ri[k + 1]), int(gj[k + 1])
        c = int(rt[i2] - rt[i] - 14 * rch[i])
        dcost = int(gt[j2] - gt[j] - 14 * gch[j2])
        nxt = int(rpc[i2])
        if nxt in HANDLERS and nxt != int(rpc[i]) and i2 == i + 1 and j2 == j + 1:
            key = HANDLERS[nxt]
        elif i2 == i + 1 and j2 == j + 1:
            key = form(rom, int(rpc[i]), cache)
            if rskip[i]:
                key += "  [ref skipped a refresh]"
        elif nxt in HANDLERS:
            key = "wait loop, then " + HANDLERS[nxt]
        else:
            key = "wait loop or deferred span"
        forms[key][c - dcost] += 1
        if c != dcost and key not in firsts:
            firsts[key] = (int(rt[i]), int(rpc[i]))
    step_table.firsts = firsts
    return forms, int(lead[sel[0]]), int(lead[sel[-1]])


def classify(forms):
    """Split forms into real cost differences and refresh placement noise."""
    real, noise = {}, 0
    for key, vals in forms.items():
        n = sum(vals.values())
        nonzero = {v: c for v, c in vals.items() if v}
        nz = sum(nonzero.values())
        if not nz:
            continue
        pos = sum(c for v, c in nonzero.items() if v > 0)
        neg = nz - pos
        only14 = all(abs(v) == 14 for v in nonzero)
        consistent = max(pos, neg) >= 0.95 * nz and nz >= 0.5 * n
        if key.startswith(("irq", "wait loop")) or consistent or not only14:
            real[key] = vals
        else:
            noise += sum(v * c for v, c in nonzero.items())
    return real, noise


def main():
    d, rom_path, lo, hi = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    show = int(sys.argv[5]) if len(sys.argv) > 5 else 40
    unit = sys.argv[6] if len(sys.argv) > 6 else "frame"
    rom = load_rom(rom_path)
    t_lo, t_hi = (lo * FRAME_MCLK, (hi + 1) * FRAME_MCLK) if unit == "frame" else (lo, hi)
    forms, l0, l1 = step_table(d, rom, t_lo, t_hi)
    real, noise = classify(forms)
    tot = sum(sum(v * c for v, c in vals.items()) for vals in forms.values())
    print(f"window {lo}..{hi} ({unit}): lead {l0} -> {l1} (change {l1 - l0}); "
          f"sum of cost differences {tot}, of which refresh-placement noise {noise}")
    print("# total_mclk differing/all  values(x count)  instruction form")
    rows = []
    for key, vals in real.items():
        s = sum(v * c for v, c in vals.items())
        nz = sum(c for v, c in vals.items() if v)
        rows.append((s, nz, sum(vals.values()), vals, key))
    for s, nz, n, vals, key in sorted(rows, key=lambda r: -abs(r[0]))[:show]:
        v = " ".join(f"{a:+d}x{b}" for a, b in sorted(vals.items(), key=lambda kv: -kv[1]) if a)[:60]
        ft, fpc = step_table.firsts.get(key, (0, 0))
        f = ft // FRAME_MCLK
        line = ((ft - f * FRAME_MCLK) // LINE_MCLK + 224) % 262
        print(f"{s:+9d} {nz:7d}/{n:<7d} {v:44.44s} first f{f}/l{line}/{fpc:06X}  {key}")


if __name__ == "__main__":
    main()
