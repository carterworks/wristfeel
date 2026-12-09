#!/usr/bin/env python3
"""Count the game's frames equal to the reference emulator's, per movie, against stored floors."""
import argparse
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from frame_pictures import fast_pixel_count, load_frame, load_hashes  # noqa: E402

FB_COLUMN = 0


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", required=True)
    parser.add_argument("--reference", required=True)
    parser.add_argument("--rom", required=True)
    parser.add_argument("--floors", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--tolerance", type=int, default=64,
                        help="most differing visible pixels for a frame to count as near")
    parser.add_argument("--movie", action="append", help="limit to these movies")
    parser.add_argument("--keep-frames", action="store_true")
    return parser.parse_args()


def load_floors(path):
    floors = {}
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        movie, equal, within = line.split()
        floors[movie] = (int(equal), int(within))
    return floors


def movie_frames(movie):
    for line in Path(f"movies/{movie}.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("# frames:"):
            return int(line.split()[2])
    return 3000


def run_both(args, movie, frames, work):
    commands = {
        "game": [args.game, "--rom", args.rom],
        "ref": [args.reference, "--rom", args.rom],
    }
    running = []
    for side, command in commands.items():
        out = work / side
        if out.exists():
            shutil.rmtree(out)
        out.mkdir(parents=True)
        running.append((side, subprocess.Popen(
            command + ["--movie", f"movies/{movie}.txt", "--frames", str(frames),
                       "--frame-every", "1", "--out", str(out)],
            stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)))
    for side, process in running:
        _, err = process.communicate()
        if process.returncode != 0:
            raise RuntimeError(f"{movie}: {side} run failed: {err.decode(errors='replace')[-400:]}")


def measure(work, frames, tolerance):
    game = load_hashes(work / "game")
    ref = load_hashes(work / "ref")
    equal = near = 0
    worst = 0
    for frame in range(frames):
        if game[frame][FB_COLUMN] == ref[frame][FB_COLUMN]:
            equal += 1
            continue
        name = f"frames/{frame:06d}.ppm"
        pixels = fast_pixel_count(load_frame(work / "game" / name), load_frame(work / "ref" / name))
        worst = max(worst, pixels)
        if pixels <= tolerance:
            near += 1
    return equal, equal + near, worst


def main():
    args = parse_args()
    floors = load_floors(args.floors)
    movies = args.movie or sorted(floors)
    work_root = Path(args.work)
    results = []
    failures = []
    for movie in movies:
        if movie not in floors:
            failures.append(f"{movie} has no floor")
            continue
        frames = movie_frames(movie)
        work = work_root / movie
        run_both(args, movie, frames, work)
        equal, within, worst = measure(work, frames, args.tolerance)
        if not args.keep_frames:
            for side in ("game", "ref"):
                shutil.rmtree(work / side / "frames", ignore_errors=True)
        equal_floor, within_floor = floors[movie]
        print(f"{movie}: frames={frames} equal={equal} (floor {equal_floor}) "
              f"within{args.tolerance}px={within} (floor {within_floor}) worst={worst}px")
        results.append(f"{movie}={equal}/{frames}")
        if equal < equal_floor:
            failures.append(f"{movie} equal {equal} < {equal_floor}")
        if within < within_floor:
            failures.append(f"{movie} within {within} < {within_floor}")
    if failures:
        print("FAIL: check-ref-pictures " + "; ".join(failures))
        return 1
    print("PASS: check-ref-pictures " + " ".join(results))
    return 0


if __name__ == "__main__":
    sys.exit(main())
