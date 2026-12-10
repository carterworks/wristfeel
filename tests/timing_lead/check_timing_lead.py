"""check-timing-lead: the game's 68000 time against the reference's at the busy-byte polls.

Runs the reference (refemu-time) and the game (ristar-trace --trace-cycles) on one movie,
aligns the two instruction streams and prints
  - the first instruction whose start time differs (frame, line, pc, lead),
  - the lead (reference time minus game time, master clocks) at each of the first N
    busy-byte polls (`tst.b $A01FFF` at 0C99E2) up to frame 414,
then compares those lines with the expectation file.  Today's expectation documents
the defect (docs/notes/timing_lead.md); the timing fix replaces it with zero leads.
"""

import argparse
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from tl_align import align  # noqa: E402
from tl_collect import collect_game, collect_ref  # noqa: E402

FRAME_MCLK = 896040
LINE_MCLK = 3420
POLL_PC = 0x0C99E2
LAST_FRAME = 414


def where(t):
    f = int(t // FRAME_MCLK)
    rel = int(t - f * FRAME_MCLK)
    return f, (rel // LINE_MCLK + 224) % 262


def measure(work, polls):
    ref = np.load(os.path.join(work, "ref.npz"))
    game = np.load(os.path.join(work, "game.npz"))
    ri, gj = align(ref["pc"], game["pc"])
    lead = ref["t"][ri] + 14 * ref["refresh"][ri].astype(np.int64) - game["t"][gj]
    rt = ref["t"][ri]
    keep = rt < (LAST_FRAME + 1) * FRAME_MCLK
    ri, lead, rt = ri[keep], lead[keep], rt[keep]
    lines = []
    nz = np.nonzero(lead)[0]
    if len(nz):
        k = int(nz[0])
        f, line = where(rt[k])
        lines.append(f"first_difference frame={f} line={line} pc={int(ref['pc'][ri[k]]):06X} "
                     f"lead={int(lead[k])}")
    else:
        lines.append("first_difference none")
    sel = np.nonzero(ref["pc"][ri] == POLL_PC)[0][:polls]
    for n, k in enumerate(sel.tolist()):
        f, line = where(rt[k])
        lines.append(f"poll {n} frame={f} line={line} lead={int(lead[k])}")
    leads = lead[sel]
    summary = (f"polls={len(sel)} lead_min={int(leads.min())} lead_median={int(np.median(leads))} "
               f"lead_max={int(leads.max())} lead_mean={leads.mean():.1f} "
               f"nonzero={int(np.count_nonzero(leads))}") if len(sel) else "polls=0"
    return lines, summary


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ref-bin", required=True)
    ap.add_argument("--game-bin", required=True)
    ap.add_argument("--rom", required=True)
    ap.add_argument("--movie", required=True)
    ap.add_argument("--frames", type=int, default=416)
    ap.add_argument("--polls", type=int, default=710)
    ap.add_argument("--work", required=True)
    ap.add_argument("--expect", required=True)
    ap.add_argument("--check-name", default="check-timing-lead")
    ap.add_argument("--write-expect", action="store_true",
                    help="store today's measurement as the expectation")
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    movie = os.path.join("movies", a.movie + ".txt")
    collect_ref(a.ref_bin, a.rom, movie, a.frames, a.work)
    collect_game(a.game_bin, a.rom, movie, a.frames, a.work)
    lines, summary = measure(a.work, a.polls)
    with open(os.path.join(a.work, "measured.txt"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print(lines[0])
    for line in lines[1:11]:
        print(line)
    if len(lines) > 11:
        print(f"... ({len(lines) - 11} more poll lines in {os.path.join(a.work, 'measured.txt')})")
    print(summary)
    if a.write_expect:
        with open(a.expect, "w") as f:
            f.write("\n".join(lines) + "\n")
        print(f"wrote {a.expect}")
    try:
        with open(a.expect) as f:
            expected = f.read().split("\n")
    except OSError:
        print(f"FAIL: {a.check_name} no expectation file {a.expect}")
        return 1
    expected = [x for x in expected if x and not x.startswith("#")]
    if expected != lines:
        for n, (e, m) in enumerate(zip(expected, lines)):
            if e != m:
                print(f"first mismatch at line {n}: expected '{e}' measured '{m}'")
                break
        else:
            print(f"line count: expected {len(expected)} measured {len(lines)}")
        print(f"FAIL: {a.check_name} movie={a.movie} measurement differs from {a.expect}")
        return 1
    print(f"PASS: {a.check_name} movie={a.movie} {lines[0].replace(' ', ',', 0)} {summary}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
