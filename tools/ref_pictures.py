#!/usr/bin/env python3
"""Count the game's frames equal to the reference emulator's, per movie and game
configuration, against stored floors."""
import argparse
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from frame_pictures import fast_pixel_count, load_frame, load_hashes  # noqa: E402

FB_COLUMN = 0

# docs/notes/sound_wiring.md, "Two configurations".
CONFIG_GAME_ARGS = {
    "held": ["--z80-held"],
    "sound": [],
}


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", required=True)
    parser.add_argument("--reference", required=True)
    parser.add_argument("--rom", required=True)
    parser.add_argument("--floors", required=True, action="append", metavar="CONFIG=FILE",
                        help="floors of one configuration (%s); repeat for each"
                        % ", ".join(CONFIG_GAME_ARGS))
    parser.add_argument("--work", required=True)
    parser.add_argument("--tolerance", type=int, default=64,
                        help="most differing visible pixels for a frame to count as near")
    parser.add_argument("--movie", action="append", help="limit to these movies")
    parser.add_argument("--config", action="append", help="limit to these configurations")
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


def parse_floor_files(specs, wanted):
    configs = {}
    for spec in specs:
        name, sep, path = spec.partition("=")
        if not sep or name not in CONFIG_GAME_ARGS:
            raise SystemExit(f"FAIL: check-ref-pictures bad --floors {spec}")
        if wanted and name not in wanted:
            continue
        configs[name] = load_floors(path)
    return configs


def movie_frames(movie):
    for line in Path(f"movies/{movie}.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("# frames:"):
            return int(line.split()[2])
    return 3000


def start(command, movie, frames, out):
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    return subprocess.Popen(
        command + ["--movie", f"movies/{movie}.txt", "--frames", str(frames),
                   "--frame-every", "1", "--out", str(out)],
        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)


def finish(process, movie, side):
    _, err = process.communicate()
    if process.returncode != 0:
        raise RuntimeError(f"{movie}: {side} run failed: {err.decode(errors='replace')[-400:]}")


def measure(game_dir, ref_dir, frames, tolerance):
    game = load_hashes(game_dir)
    ref = load_hashes(ref_dir)
    equal = near = 0
    worst = 0
    for frame in range(frames):
        if game[frame][FB_COLUMN] == ref[frame][FB_COLUMN]:
            equal += 1
            continue
        name = f"frames/{frame:06d}.ppm"
        pixels = fast_pixel_count(load_frame(game_dir / name), load_frame(ref_dir / name))
        worst = max(worst, pixels)
        if pixels <= tolerance:
            near += 1
    return equal, equal + near, worst


def main():
    args = parse_args()
    configs = parse_floor_files(args.floors, args.config)
    movies = args.movie or sorted(set().union(*(set(f) for f in configs.values())))
    work_root = Path(args.work)
    results = {name: [] for name in configs}
    failures = []
    for movie in movies:
        frames = movie_frames(movie)
        work = work_root / movie
        ref_dir = work / "ref"
        reference = start([args.reference, "--rom", args.rom], movie, frames, ref_dir)
        # The game runs once per configuration while the reference's frames stay;
        # one game run at a time keeps the scratch space to two runs' frames.
        for name, floors in configs.items():
            if movie not in floors:
                failures.append(f"{movie} has no {name} floor")
                continue
            game_dir = work / f"game-{name}"
            game = start([args.game, "--rom", args.rom] + CONFIG_GAME_ARGS[name],
                         movie, frames, game_dir)
            finish(game, movie, f"game ({name})")
            if reference:
                finish(reference, movie, "reference")
                reference = None
            equal, within, worst = measure(game_dir, ref_dir, frames, args.tolerance)
            if not args.keep_frames:
                shutil.rmtree(game_dir / "frames", ignore_errors=True)
            equal_floor, within_floor = floors[movie]
            print(f"{movie} {name}: frames={frames} equal={equal} (floor {equal_floor}) "
                  f"within{args.tolerance}px={within} (floor {within_floor}) worst={worst}px",
                  flush=True)
            results[name].append(f"{movie}:{equal}/{frames}")
            if equal < equal_floor:
                failures.append(f"{name} {movie} equal {equal} < {equal_floor}")
            if within < within_floor:
                failures.append(f"{name} {movie} within {within} < {within_floor}")
        if reference:
            finish(reference, movie, "reference")
        if not args.keep_frames:
            shutil.rmtree(ref_dir / "frames", ignore_errors=True)
    if failures:
        print("FAIL: check-ref-pictures " + "; ".join(failures))
        return 1
    print("PASS: check-ref-pictures "
          + " ".join(f"{name}={','.join(found)}" for name, found in results.items()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
