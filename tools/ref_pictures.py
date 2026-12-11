#!/usr/bin/env python3
"""Count the game's frames equal to the reference emulator's, per movie and game
configuration, against stored floors.

Movies and configurations run in parallel (tools/run_jobs.py: --jobs, RISTAR_JOBS,
SERIAL=1); the lines are printed in movie order whatever the parallelism.  The
reference's capture of a movie (its hashes.txt and the frames the game was found
to differ on) is kept in a content-addressed cache (tools/capture_cache.py): a
frame the cache lacks, or any damage to an entry, runs the reference again.
REFRESH=1 or --no-cache always runs it."""
import argparse
import shutil
import subprocess
import sys
import threading
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from capture_cache import CacheCorrupt, CaptureCache, make_key  # noqa: E402
from frame_pictures import fast_pixel_count, load_frame, load_hashes  # noqa: E402
from run_jobs import Slots, default_parallel  # noqa: E402

FB_COLUMN = 0
RUN_WEIGHT_MB = 64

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
    parser.add_argument("--jobs", type=int, default=default_parallel())
    parser.add_argument("--cache", default="build/cache/captures")
    parser.add_argument("--no-cache", action="store_true")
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


def run_arguments(movie_path, frames, out):
    return ["--movie", movie_path, "--frames", str(frames), "--frame-every", "1", "--out", out]


def run(command, movie, frames, out):
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    process = subprocess.run(command + run_arguments(f"movies/{movie}.txt", frames, str(out)),
                             stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    return process.returncode, process.stderr.decode(errors="replace")[-400:]


def differing_frames(game_dir, ref_dir, frames):
    game = load_hashes(game_dir)
    ref = load_hashes(ref_dir)
    return [frame for frame in range(frames) if game[frame][FB_COLUMN] != ref[frame][FB_COLUMN]]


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


def frame_file(frame):
    return f"frames/{frame:06d}.ppm"


class Reference:
    """The reference's capture of one movie, from the cache or from a run."""

    def __init__(self, args, cache, slots, movie, frames, ref_dir):
        self.args, self.cache, self.slots = args, cache, slots
        self.movie, self.frames, self.ref_dir = movie, frames, ref_dir
        # The key is the capture's whole command line, with each file named by
        # its content; the output directory does not change what is written.
        # The storage format is versioned inside make_key, and a format change
        # that is not versioned fails the stored checksums and is captured again.
        self.key, self.key_text = make_key(
            "refemu-frames",
            {"reference": args.reference, "rom": args.rom, "movie": f"movies/{movie}.txt"},
            ["<reference>", "--rom", "<rom>"] + run_arguments("<movie>", frames, "<out>"))
        self.entry = None
        self.ran = False
        self.events = []

    def capture(self):
        with self.slots.hold(RUN_WEIGHT_MB, self.frames + 1):
            code, err = run([self.args.reference, "--rom", self.args.rom], self.movie,
                            self.frames, self.ref_dir)
        if code != 0:
            raise RuntimeError(f"{self.movie}: reference run failed: {err}")
        self.ran = True

    def prepare(self):
        """Makes ref_dir/hashes.txt; runs the reference on a miss."""
        if self.cache is None:
            self.capture()
            return
        with self.cache.locked(self.key):
            self.entry = self.cache.open(self.key)
            if self.entry is not None and self.entry.has("hashes.txt"):
                if self.ref_dir.exists():
                    shutil.rmtree(self.ref_dir)
                (self.ref_dir / "frames").mkdir(parents=True)
                try:
                    self.entry.extract("hashes.txt", self.ref_dir / "hashes.txt")
                    self.events.append("hit")
                    return
                except CacheCorrupt as error:
                    self.events.append(f"damaged ({error})")
                    self.cache.drop(self.key)
            self.capture()
            self.entry = self.cache.store(self.key, self.key_text,
                                          {"hashes.txt": (self.ref_dir / "hashes.txt").read_bytes()},
                                          replace=True)
            self.events.append("captured")

    def provide(self, needed):
        """Makes ref_dir/frames/ hold every needed frame."""
        if self.ran:
            return
        with self.cache.locked(self.key):
            entry = self.cache.open(self.key)
            missing = [frame for frame in needed if entry is None or not entry.has(frame_file(frame))]
            if not missing:
                try:
                    for frame in needed:
                        entry.extract(frame_file(frame), self.ref_dir / frame_file(frame))
                    return
                except CacheCorrupt as error:
                    self.events.append(f"damaged ({error})")
                    self.cache.drop(self.key)
            else:
                self.events.append(f"frames-missing={len(missing)}")
            self.capture()

    def keep(self, needed):
        if self.cache is None or not self.ran:
            return
        files = {"hashes.txt": (self.ref_dir / "hashes.txt").read_bytes()}
        for frame in needed:
            files[frame_file(frame)] = (self.ref_dir / frame_file(frame)).read_bytes()
        with self.cache.locked(self.key):
            self.cache.store(self.key, self.key_text, files)


def process_movie(args, configs, cache, slots, pool, movie):
    frames = movie_frames(movie)
    work = Path(args.work) / movie
    reference = Reference(args, cache, slots, movie, frames, work / "ref")
    lines, failures, results = [], [], {}
    wanted = []
    for name, floors in configs.items():
        if movie not in floors:
            failures.append(f"{movie} has no {name} floor")
        else:
            wanted.append(name)

    errors = []

    def game_run(name):
        try:
            with slots.hold(RUN_WEIGHT_MB, frames):
                code, err = run([args.game, "--rom", args.rom] + CONFIG_GAME_ARGS[name],
                                movie, frames, work / f"game-{name}")
            if code != 0:
                errors.append(f"{movie}: game ({name}) run failed: {err}")
        except Exception as error:  # noqa: BLE001 - reported as the movie's failure
            errors.append(f"{movie}: game ({name}): {error}")

    threads = [threading.Thread(target=game_run, args=(name,)) for name in wanted]
    for thread in threads:
        thread.start()
    try:
        reference.prepare()
    finally:
        for thread in threads:
            thread.join()
    if errors:
        raise RuntimeError("; ".join(errors))

    needed = sorted(set().union(*(differing_frames(work / f"game-{name}", reference.ref_dir, frames)
                                  for name in wanted)))
    reference.provide(needed)
    for name in wanted:
        game_dir = work / f"game-{name}"
        with slots.hold(16, frames + 2):
            equal, within, worst = pool.submit(measure, game_dir, reference.ref_dir, frames,
                                               args.tolerance).result()
        if not args.keep_frames:
            shutil.rmtree(game_dir / "frames", ignore_errors=True)
        equal_floor, within_floor = configs[name][movie]
        lines.append(f"{movie} {name}: frames={frames} equal={equal} (floor {equal_floor}) "
                     f"within{args.tolerance}px={within} (floor {within_floor}) worst={worst}px")
        results[name] = f"{movie}:{equal}/{frames}"
        if equal < equal_floor:
            failures.append(f"{name} {movie} equal {equal} < {equal_floor}")
        if within < within_floor:
            failures.append(f"{name} {movie} within {within} < {within_floor}")
    reference.keep(needed)
    if not args.keep_frames:
        shutil.rmtree(reference.ref_dir / "frames", ignore_errors=True)
    return lines, failures, results, reference.events


def main():
    args = parse_args()
    configs = parse_floor_files(args.floors, args.config)
    movies = args.movie or sorted(set().union(*(set(f) for f in configs.values())))
    cache = None if args.no_cache else CaptureCache(args.cache)
    slots = Slots(args.jobs)
    results = {name: [] for name in configs}
    failures = []
    outcomes = {}
    done = {movie: threading.Event() for movie in movies}

    with ProcessPoolExecutor(max_workers=max(1, min(args.jobs, len(movies) * len(configs)))) as pool:
        def worker(movie):
            try:
                outcomes[movie] = process_movie(args, configs, cache, slots, pool, movie)
            except Exception as error:  # noqa: BLE001 - one movie's failure must not hide the rest
                outcomes[movie] = ([], [str(error)], {}, [])
            finally:
                done[movie].set()

        for movie in sorted(movies, key=movie_frames, reverse=True):
            threading.Thread(target=worker, args=(movie,), daemon=True).start()
        events = {}
        for movie in movies:
            done[movie].wait()
            lines, movie_failures, movie_results, movie_events = outcomes[movie]
            for line in lines:
                print(line, flush=True)
            failures.extend(movie_failures)
            for name, found in movie_results.items():
                results[name].append(found)
            for event in movie_events:
                kind = event.split(" ")[0].split("=")[0]
                events[kind] = events.get(kind, 0) + 1
    if cache is not None:
        print("reference captures: " + " ".join(f"{kind}={count}" for kind, count in sorted(events.items())),
              file=sys.stderr, flush=True)
    if failures:
        print("FAIL: check-ref-pictures " + "; ".join(failures))
        return 1
    print("PASS: check-ref-pictures "
          + " ".join(f"{name}={','.join(found)}" for name, found in results.items()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
