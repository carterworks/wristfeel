"""Split the lead at each busy-byte poll into its sources since the frame's VINT entry.

lead(poll) = lead(VINT handler entry) + sum of the per-step differences in between,
grouped by cause.  The lead at the VINT entry is split into the entry-cost
difference (reference phase rule minus the game's 308) and the rest (where the
two runs left the wait loop, refresh placement).
"""

import collections
import sys

import numpy as np

from tl_decompose import form, game_refresh, FRAME_MCLK, LINE_MCLK
from tl_dis import load_rom

POLL_PC = 0x0C99E2
VINT_PC = 0x004284
HINT_PC = 0xFFEA70
TABLE_FORMS = {
    "add.l dn, dn", "adda.l dn, an", "add.l an, dn", "sub.l an, dn", "sub.l dn, dn",
    "andi.l #N, dn", "addq.w #N, an", "adda.w #N, an", "suba.w #N, an", "bset #N, dn",
    "bclr #N, dn", "bchg #N, dn", "add.w #N, dn", "add.b #N, dn", "sub.w #N, dn",
    "sub.b #N, dn", "and.w #N, dn", "and.b #N, dn", "or.w #N, dn", "or.b #N, dn",
    "and.l dn, dn", "or.l dn, dn", "adda.l an, an", "suba.l dn, an", "suba.l an, an",
    "addi.w #N, dn", "subi.w #N, dn", "andi.w #N, dn", "ori.w #N, dn",
}
CATS = ["opcode cost table", "MULS/MULU", "DIVU/DIVS", "irq entry", "VDP port / wait loop",
        "refresh"]


def entry_cost(t_rel):
    phase = (t_rel // 7) % 10
    return 7 * (50 + (10 - phase) % 10)


def typical_cost(rpc, rt, rch, pc, cache):
    """Most common reference cost of the instruction at pc (refresh removed)."""
    if pc not in cache:
        idx = np.nonzero(rpc[:-1] == pc)[0]
        dt = (rt[idx + 1] - rt[idx] - 14 * rch[idx].astype(np.int64))
        vals, counts = np.unique(dt[(dt > 0) & (dt < 400)], return_counts=True)
        cache[pc] = int(vals[np.argmax(counts)]) if len(vals) else 0
    return cache[pc]


def ref_entry(rpc, rt, rch, i_handler, cache):
    """Entry cost the reference charged: handler start minus the acceptance time."""
    prev = i_handler - 1
    t_accept = int(rt[prev]) + 14 * int(rch[prev]) + typical_cost(rpc, rt, rch, int(rpc[prev]), cache)
    return int(rt[i_handler]) - t_accept, t_accept


def category(key, diff):
    if key.startswith(("irq", "wait loop, then")):
        return "irq entry" if key.startswith("irq") else "VDP port / wait loop"
    if key.startswith("wait loop"):
        return "VDP port / wait loop"
    base = key.split("  [")[0]
    if base.startswith(("muls", "mulu")):
        return "MULS/MULU"
    if base.startswith(("divu", "divs")):
        return "DIVU/DIVS"
    if base in TABLE_FORMS:
        return "opcode cost table"
    if abs(diff) == 14 or diff == 0:
        return "refresh"
    return "VDP port / wait loop"


def per_step(d, rom, t_end):
    ref = np.load(f"{d}/ref.npz")
    game = np.load(f"{d}/game.npz")
    al = np.load(f"{d}/align_game.npz")
    rpc, rt, rch, rskip = ref["pc"], ref["t"], ref["refresh"], ref["skip"]
    gt = game["t"]
    gch = game_refresh(gt)
    ri, gj, lead = al["ri"], al["gj"], al["lead"]
    n = int(np.searchsorted(rt[ri], t_end))
    cat_idx = {c: x for x, c in enumerate(CATS)}
    contrib = np.zeros((n, len(CATS)), dtype=np.int64)
    cache = {}
    for k in range(n - 1):
        i, j, i2, j2 = int(ri[k]), int(gj[k]), int(ri[k + 1]), int(gj[k + 1])
        c = int(rt[i2] - rt[i] - 14 * rch[i])
        dc = int(gt[j2] - gt[j] - 14 * gch[j2])
        diff = c - dc
        refresh = 14 * (int(rch[i2]) - int(gch[j2]))
        nxt = int(rpc[i2])
        if nxt in (VINT_PC, HINT_PC) and nxt != int(rpc[i]):
            key = "irq" if (i2 == i + 1 and j2 == j + 1) else "wait loop, then irq"
        elif i2 == i + 1 and j2 == j + 1:
            key = form(rom, int(rpc[i]), cache)
        else:
            key = "wait loop"
        cat = category(key, diff)
        contrib[k + 1, cat_idx[cat]] += diff
        contrib[k + 1, cat_idx["refresh"]] += refresh
    cum = np.cumsum(contrib, axis=0)
    return ref, ri[:n], lead[:n], cum


def main():
    d, rom_path = sys.argv[1], sys.argv[2]
    max_frame = int(sys.argv[3])
    limit = int(sys.argv[4]) if len(sys.argv) > 4 else 10 ** 9
    rom = load_rom(rom_path)
    ref, ri, lead, cum = per_step(d, rom, (max_frame + 1) * FRAME_MCLK)
    rpc, rt = ref["pc"], ref["t"]
    pcs = rpc[ri]
    vint_k = np.nonzero(pcs == VINT_PC)[0]
    poll_k = np.nonzero(pcs == POLL_PC)[0][:limit]
    cost_cache = {}
    print("# k frame line ref_t lead | lead_at_vint = entry_diff + rest | " + " | ".join(CATS))
    for n, k in enumerate(poll_k.tolist()):
        v = vint_k[vint_k < k]
        if not len(v):
            continue
        v = int(v[-1])
        t = int(rt[ri[k]])
        f = t // FRAME_MCLK
        line = ((t - f * FRAME_MCLK) // LINE_MCLK + 224) % 262
        e, t_acc = ref_entry(rpc, rt, ref["refresh"], int(ri[v]), cost_cache)
        rel = t_acc - (t_acc // FRAME_MCLK) * FRAME_MCLK
        ent = (entry_cost(rel) - 308) if e == entry_cost(rel) else (e - 308)
        parts = cum[k] - cum[v]
        lv = int(lead[v])
        check = lv + int(parts.sum())
        assert check == int(lead[k]), (check, int(lead[k]))
        print(f"{n} {f} {line} {t} {int(lead[k])} | {lv} = {ent} + {lv - ent} | "
              + " | ".join(str(int(x)) for x in parts))


if __name__ == "__main__":
    main()
