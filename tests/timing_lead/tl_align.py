"""Align the reference's and the game's instruction streams and record the time lead.

The game's trace has no record at deferred addresses (hand-written functions) and the
two streams can differ in the number of iterations of a wait loop, so the alignment is
greedy: equal PCs match; on a mismatch, skipping reference records up to the game's
next PC (a deferred address) competes with skipping game records up to the next few
reference PCs (an extra loop iteration), and the shorter skip wins.  The lead of a matched pair is reference time minus game time, with
the reference's refresh charge moved to the start of its instruction as the game's
record does.
"""

import sys

import numpy as np

LOOKAHEAD = 20000
CONFIRM = 4


def _find(seq, start, target_window, limit):
    end = min(len(seq) - len(target_window), start + limit)
    first = target_window[0]
    pos = start
    while pos < end:
        try:
            pos = seq.index(first, pos, end)
        except ValueError:
            return None
        if seq[pos:pos + len(target_window)] == target_window:
            return pos
        pos += 1
    return None


def align(rpc, gpc):
    rl = rpc.tolist()
    gl = gpc.tolist()
    i = j = 0
    ri, gj = [], []
    nr, ng = len(rl), len(gl)
    while i < nr and j < ng:
        if rl[i] == gl[j]:
            ri.append(i)
            gj.append(j)
            i += 1
            j += 1
            continue
        a = _find(rl, i + 1, gl[j:j + 1], LOOKAHEAD)
        b = _find(gl, j + 1, rl[i:i + CONFIRM], LOOKAHEAD)
        if a is None and b is None:
            break
        if b is None or (a is not None and a - i <= b - j):
            i = a
        else:
            j = b
    return np.array(ri, dtype=np.int64), np.array(gj, dtype=np.int64)


def main():
    d = sys.argv[1]
    game_name = sys.argv[2] if len(sys.argv) > 2 else "game"
    ref = np.load(f"{d}/ref.npz")
    game = np.load(f"{d}/{game_name}.npz")
    ri, gj = align(ref["pc"], game["pc"])
    ref_eff = ref["t"] + 14 * ref["refresh"].astype(np.int64)
    lead = ref_eff[ri] - game["t"][gj]
    np.savez(f"{d}/align_{game_name}.npz", ri=ri, gj=gj, lead=lead)
    print(f"matched={len(ri)} ref={len(ref['pc'])} game={len(game['pc'])} "
          f"last_ref={ri[-1]} last_game={gj[-1]}")


if __name__ == "__main__":
    main()
