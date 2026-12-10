"""Collect per-instruction 68000 start times from the reference and from the game.

Both sides are written as numpy arrays: pc (uint32), t (int64, master clocks from
power-on: frame * 896040 + the frame-relative counter), refresh (bool, the reference
charged its 14-mclk refresh at this instruction, after the record; always False for the
game, whose record already includes it), and for the reference skip (the instruction
moved the refresh deadline by one period without a charge) and deadline.
"""

import argparse
from array import array
import os
import subprocess
import sys
import threading

import numpy as np

FRAME_MCLK = 896040


def collect_ref(ref_bin, rom, movie, frames, out_dir):
    trace = os.path.join(out_dir, "ref_time.bin")
    bus = os.path.join(out_dir, "ref_z80_bus.log")
    subprocess.run([ref_bin, "--rom", rom, "--movie", movie, "--frames", str(frames),
                    "--out", os.path.join(out_dir, "ref_run"),
                    "--m68k-time-trace", trace, "--z80-bus-log", bus],
                   check=True, stdout=subprocess.DEVNULL)
    raw = np.fromfile(trace, dtype="<u4").reshape(-1, 4)
    frame = raw[:, 0].astype(np.int64)
    pc = raw[:, 1].copy()
    t = raw[:, 2].astype(np.int32).astype(np.int64) + frame * FRAME_MCLK
    deadline = raw[:, 3].astype(np.int32).astype(np.int64) + frame * FRAME_MCLK
    # Absolute times, so that an instruction across a frame end is classified
    # too; and only a deadline that changed can mean a refresh, because a skip
    # can leave the deadline exactly one period after the next instruction start.
    changed = deadline[1:] != deadline[:-1]
    moved = deadline[1:] - t[:-1]
    refresh = np.zeros(len(pc), dtype=bool)
    skip = np.zeros(len(pc), dtype=bool)
    refresh[:-1] = changed & ((moved == 896) | (moved == 2 * 896))
    skip[:-1] = changed & (~refresh[:-1] | (moved == 2 * 896))
    os.remove(trace)
    np.savez(os.path.join(out_dir, "ref.npz"), pc=pc, t=t, refresh=refresh, skip=skip,
             deadline=deadline)
    return len(pc)


def collect_game(game_bin, rom, movie, frames, out_dir, held=False):
    fifo = os.path.join(out_dir, "game_dump.fifo")
    if os.path.exists(fifo):
        os.remove(fifo)
    os.mkfifo(fifo)
    cmd = [game_bin, "--rom", rom, "--movie", movie, "--frames", str(frames),
           "--out", os.path.join(out_dir, "game_run"), "--trace-dump", fifo,
           "--trace-from", "0", "--trace-count", str(1 << 40), "--trace-cycles"]
    if held:
        cmd.append("--z80-held")
    proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL)
    pcs = array("I")
    ts = array("q")
    frame = 0
    last = None
    with open(fifo, "rb") as f:
        for line in f:
            fields = line.split()
            t = int(fields[19])
            # The dumped counter only rises inside a frame and drops by one frame at
            # its end; an instruction that stalls across the end (a VDP write held for
            # most of a frame) makes that drop much smaller than a frame.
            if last is not None and t < last:
                frame += 1
            last = t
            pcs.append(int(fields[1], 16))
            ts.append(t + frame * FRAME_MCLK)
    if proc.wait() != 0:
        sys.exit(f"game run failed: {cmd}")
    os.remove(fifo)
    pc = np.frombuffer(pcs, dtype=np.uint32).copy()
    t = np.frombuffer(ts, dtype=np.int64).copy()
    name = "game_held.npz" if held else "game.npz"
    np.savez(os.path.join(out_dir, name), pc=pc, t=t, refresh=np.zeros(len(pc), dtype=bool))
    return len(pc)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ref-bin", required=True)
    ap.add_argument("--game-bin", required=True)
    ap.add_argument("--rom", required=True)
    ap.add_argument("--movie", required=True)
    ap.add_argument("--frames", type=int, required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--held", action="store_true", help="also collect the z80-held game")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    results = {}

    def run(name, fn, *args):
        results[name] = fn(*args)

    threads = [threading.Thread(target=run, args=("ref", collect_ref, a.ref_bin, a.rom, a.movie, a.frames, a.out))]
    for th in threads:
        th.start()
    results["game"] = collect_game(a.game_bin, a.rom, a.movie, a.frames, a.out)
    for th in threads:
        th.join()
    if a.held:
        results["game_held"] = collect_game(a.game_bin, a.rom, a.movie, a.frames, a.out, held=True)
    print(" ".join(f"{k}={v}" for k, v in sorted(results.items())))


if __name__ == "__main__":
    main()
