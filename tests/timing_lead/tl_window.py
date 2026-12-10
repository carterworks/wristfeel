"""List the lead changes in a time window (abs mclk), skipping +-14 refresh swaps."""
import sys

import numpy as np

from tl_decompose import game_refresh, form, FRAME_MCLK, LINE_MCLK
from tl_dis import load_rom


def main():
    d, rom_path, t0, t1 = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    rom = load_rom(rom_path)
    ref = np.load(f"{d}/ref.npz")
    game = np.load(f"{d}/game.npz")
    al = np.load(f"{d}/align_game.npz")
    rpc, rt, rch = ref["pc"], ref["t"], ref["refresh"]
    gt = game["t"]
    gch = game_refresh(gt)
    ri, gj, lead = al["ri"], al["gj"], al["lead"]
    sel = np.nonzero((rt[ri] >= t0) & (rt[ri] < t1))[0]
    cache = {}
    for k in sel[:-1].tolist():
        i, j, i2, j2 = int(ri[k]), int(gj[k]), int(ri[k + 1]), int(gj[k + 1])
        c = int(rt[i2] - rt[i] - 14 * rch[i])
        dc = int(gt[j2] - gt[j] - 14 * gch[j2])
        if c == dc:
            continue
        f = int(rt[i] // FRAME_MCLK)
        rel = int(rt[i] - f * FRAME_MCLK)
        line = (rel // LINE_MCLK + 224) % 262
        print(f"f{f} l{line:3d} t={int(rt[i])} lead={int(lead[k]):5d} -> {int(lead[k+1]):5d}  costdiff={c-dc:+5d} "
              f"span=({i2-i},{j2-j}) {int(rpc[i]):06X} {form(rom, int(rpc[i]), cache)} -> {int(rpc[i2]):06X}")


if __name__ == "__main__":
    main()
