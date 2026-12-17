#!/usr/bin/env python3
"""Count the game's frames equal to the reference emulator's, per movie and game
configuration, against stored floors.

Movies and configurations run in parallel (tools/run_jobs.py: --jobs, RISTAR_JOBS,
SERIAL=1); the lines are printed in movie order whatever the parallelism.  The
reference's capture of a movie (its hashes.txt and the frames the game was found
to differ on) is kept in a content-addressed cache (tools/capture_cache.py): a
frame the cache lacks, or any damage to an entry, runs the reference again.
REFRESH=1 or --no-cache always runs it.

--plan FILE replays each listed movie and configuration for a prefix only, judged
against that prefix's floors (lines `MOVIE CONFIG FRAMES EQUAL_FLOOR WITHIN_FLOOR`,
written by tools/core_plan.py); --equal-map DIR writes, per movie and
configuration, which frames were equal, near or different, from which the plan's
prefix floors are computed."""
import argparse
import datetime
import os
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from capture_cache import CacheCorrupt, CaptureCache, make_key  # noqa: E402
from frame_pictures import load_frame, load_hashes  # noqa: E402
from run_jobs import Slots, default_parallel  # noqa: E402

NONZERO_BYTE = bytes([0] + [1] * 255)

FB_COLUMN = 0
RUN_WEIGHT_MB = 64


def fast_pixel_count(ours, reference):
    if ours == reference:
        return 0
    difference = (int.from_bytes(ours, "big") ^ int.from_bytes(reference, "big")).to_bytes(len(ours), "big")
    translated = difference.translate(NONZERO_BYTE)
    joined = (int.from_bytes(translated[0::3], "big")
              | int.from_bytes(translated[1::3], "big")
              | int.from_bytes(translated[2::3], "big"))
    return joined.bit_count()


def timing(movie, phase, seconds):
    if os.environ.get("RISTAR_PICTURE_TIMING") == "1":
        print(f"picture timing: {movie} {phase} {seconds:.1f}s", file=sys.stderr, flush=True)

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
    parser.add_argument("--plan", help="replay only these prefixes, with these floors")
    parser.add_argument("--equal-map", help="write <movie>-<config>.txt per-frame results here")
    parser.add_argument("--label", help="label in the PASS/FAIL line (default check-ref-pictures)")
    return parser.parse_args()


def one_line(text):
    return "; ".join(line.strip() for line in str(text).splitlines() if line.strip())


def load_plan(path):
    """{config: {movie: (frames, equal_floor, within_floor, trap_only_beyond)}}"""
    plan = {}
    for number, raw in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        code, _, comment = raw.partition("#")
        line = code.strip()
        if not line:
            continue
        fields = line.split()
        if len(fields) not in (5, 6) or fields[1] not in CONFIG_GAME_ARGS:
            raise SystemExit(one_line(
                f"FAIL: check-ref-pictures {path}:{number}: want MOVIE CONFIG FRAMES EQUAL WITHIN [START]"))
        movie, config, frames, equal, within = fields[:5]
        start = int(fields[5]) if len(fields) == 6 else 0
        if start < 0 or start >= int(frames):
            raise SystemExit(one_line(
                f"FAIL: check-ref-pictures {path}:{number}: bad START {start} for FRAMES {frames}"))
        beyond = "trap-only-beyond" in comment.split()
        plan.setdefault(config, {})[movie] = (int(frames), int(equal), int(within), beyond, start)
    return plan


def load_plan_meta(path):
    meta = {}
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        if line.startswith("# meta:"):
            for token in line[len("# meta:"):].split():
                key, sep, value = token.partition("=")
                if sep:
                    meta[key] = value
        elif line.startswith("# ") and " plan: " in line and "target" not in meta:
            meta["target"] = line[2:].split(" plan:", 1)[0]
    for key in ("seed", "replayed", "corpus_frames"):
        if key in meta:
            meta[key] = int(meta[key])
    return meta or None


def sample_suffix(meta):
    keys = ("target", "seed", "replayed", "corpus_frames", "worst_window")
    if not meta or any(key not in meta for key in keys):
        return ""
    return (f" seed={meta['seed']} replayed={meta['replayed']} of {meta['corpus_frames']} "
            f"worst_window={meta['worst_window']} "
            f'replay="SAMPLE_SEED={meta["seed"]} ./dev {meta["target"]}"')


def append_sample(meta, passed, detail=""):
    keys = ("target", "seed", "replayed", "corpus_frames")
    if not meta or any(key not in meta for key in keys):
        return
    line = (f"{datetime.datetime.now().astimezone().isoformat(timespec='seconds')} "
            f"{meta['target']} seed={meta['seed']} replayed={meta['replayed']} of "
            f"{meta['corpus_frames']} ")
    line += "PASS" if passed else "FAIL " + one_line(detail)
    path = Path("build/test-times/samples.txt")
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as handle:
        handle.write(line + "\n")


def run_length(marks):
    """'eeeex' -> 'e4 x1'"""
    out = []
    for mark in marks:
        if out and out[-1][0] == mark:
            out[-1][1] += 1
        else:
            out.append([mark, 1])
    return " ".join(f"{mark}{count}" for mark, count in out)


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
            raise SystemExit(one_line(f"FAIL: check-ref-pictures bad --floors {spec}"))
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


TOOLS_DIR = Path(__file__).resolve().parent
CAPTURE_TOOL_FILES = (
    "capture_cache.py",
    "frame_pictures.py",
    "ref_pictures.py",
    "run_jobs.py",
    "slot_pool.py",
)


def capture_files(args, movie):
    files = {
        "reference": args.reference,
        "rom": args.rom,
        "movie": f"movies/{movie}.txt",
    }
    for name in CAPTURE_TOOL_FILES:
        files[f"tool:{name}"] = TOOLS_DIR / name
    return files


def capture_key(args, movie, frames):
    return make_key(
        "refemu-frames",
        capture_files(args, movie),
        ["<reference>", "--rom", "<rom>"] + run_arguments("<movie>", frames, "<out>"))


def run(command, movie, frames, out):
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    process = subprocess.run(command + run_arguments(f"movies/{movie}.txt", frames, str(out)),
                             stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    return process.returncode, process.stderr.decode(errors="replace")[-400:]


def differing_frames(game_dir, ref_dir, start, end):
    game = load_hashes(game_dir)
    ref = load_hashes(ref_dir)
    return [frame for frame in range(start, end) if game[frame][FB_COLUMN] != ref[frame][FB_COLUMN]]


def measure(game_dir, ref_dir, start, end, tolerance):
    game = load_hashes(game_dir)
    ref = load_hashes(ref_dir)
    equal = near = 0
    worst = 0
    marks = []
    for frame in range(start, end):
        if game[frame][FB_COLUMN] == ref[frame][FB_COLUMN]:
            equal += 1
            marks.append("e")
            continue
        name = f"frames/{frame:06d}.ppm"
        pixels = fast_pixel_count(load_frame(game_dir / name), load_frame(ref_dir / name))
        worst = max(worst, pixels)
        if pixels <= tolerance:
            near += 1
            marks.append("w")
        else:
            marks.append("x")
    return equal, equal + near, worst, run_length(marks)


def frame_file(frame):
    return f"frames/{frame:06d}.ppm"


class Reference:
    """The reference's capture of one movie, from the cache or from a run."""

    def __init__(self, args, cache, slots, movie, frames, ref_dir):
        self.args, self.cache, self.slots = args, cache, slots
        self.movie, self.frames, self.ref_dir = movie, frames, ref_dir
        # The key is the capture's whole command line and every tool file the
        # capture path imports or executes, with each file named by its content;
        # the output directory does not change what is written.  The storage
        # format is versioned inside make_key, and a format change that is not
        # versioned fails the stored checksums and is captured again.
        self.key, self.key_text = capture_key(args, movie, frames)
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

    def has_frame_in_range(self, start, end):
        if self.entry is None:
            return False
        for name in self.entry.rows:
            if not name.startswith("frames/") or not name.endswith(".ppm"):
                continue
            try:
                frame = int(name[len("frames/"):-len(".ppm")])
            except ValueError:
                continue
            if start <= frame < end:
                return True
        return False

    def prepare(self, ranges=()):
        """Makes ref_dir/hashes.txt; runs the reference on a miss or a range
        whose differing frames the cached hashes entry does not carry."""
        if self.cache is None:
            self.capture()
            return
        with self.cache.locked(self.key):
            self.entry = self.cache.open(
                self.key, lambda error: self.events.append(f"damaged ({error})"))
            if self.entry is not None and self.entry.has("hashes.txt"):
                if self.ref_dir.exists():
                    shutil.rmtree(self.ref_dir)
                (self.ref_dir / "frames").mkdir(parents=True)
                try:
                    self.entry.extract("hashes.txt", self.ref_dir / "hashes.txt")
                    if any(start > 0 and not self.has_frame_in_range(start, end)
                           for start, end in ranges):
                        self.events.append("frames-missing-range")
                        self.capture()
                        self.events.append("captured")
                        return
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
            entry = self.cache.open(
                self.key, lambda error: self.events.append(f"damaged ({error})"))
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
    """configs: {config: {movie: (frames, equal_floor, within_floor, trap_only_beyond)}}"""
    started = time.monotonic()
    work = Path(args.work) / movie
    lines, failures, results = [], [], {}
    wanted = []
    for name, floors in configs.items():
        if movie in floors:
            wanted.append(name)
        elif not args.plan:
            failures.append(f"{movie} has no {name} floor")
    if not wanted:
        if args.plan:
            failures.append(f"{movie} has no entry in {args.plan}")
        elif not failures:
            failures.append(f"{movie} has no floor")
        return lines, failures, results, []
    config_frames = {name: configs[name][movie][0] for name in wanted}
    own_frames = movie_frames(movie)
    measure_ranges = {
        name: (configs[name][movie][4], own_frames if configs[name][movie][3] else config_frames[name])
        for name in wanted
    }
    # The reference always captures the whole movie and no more, so a planned prefix
    # or a pin past the movie's end reuses one cached capture of the whole movie.
    frames = own_frames
    reference = Reference(args, cache, slots, movie, frames, work / "ref")

    errors = []

    def game_run(name):
        before = time.monotonic()
        try:
            with slots.hold(RUN_WEIGHT_MB, config_frames[name]):
                code, err = run([args.game, "--rom", args.rom] + CONFIG_GAME_ARGS[name],
                                movie, config_frames[name], work / f"game-{name}")
            if code != 0:
                errors.append(f"{movie}: game ({name}) run failed: {err}")
        except Exception as error:  # noqa: BLE001 - reported as the movie's failure
            errors.append(f"{movie}: game ({name}): {error}")
        timing(movie, f"game-{name}", time.monotonic() - before)

    threads = [threading.Thread(target=game_run, args=(name,)) for name in wanted]
    for thread in threads:
        thread.start()
    prepare_started = time.monotonic()
    try:
        reference.prepare([measure_ranges[name] for name in wanted])
    finally:
        for thread in threads:
            thread.join()
    timing(movie, "reference-prepare", time.monotonic() - prepare_started)
    if errors:
        raise RuntimeError("; ".join(error.strip() for error in errors))

    differed_started = time.monotonic()
    needed = sorted(set().union(*(differing_frames(work / f"game-{name}", reference.ref_dir,
                                                   *measure_ranges[name])
                                  for name in wanted)))
    timing(movie, "differing-frames", time.monotonic() - differed_started)
    provide_started = time.monotonic()
    reference.provide(needed)
    timing(movie, "reference-provide", time.monotonic() - provide_started)
    for name in wanted:
        game_dir = work / f"game-{name}"
        length = config_frames[name]
        measure_start, measure_end = measure_ranges[name]
        measure_length = measure_end - measure_start
        measure_started = time.monotonic()
        with slots.hold(16, length + 2):
            equal, within, worst, marks = pool.submit(measure, game_dir, reference.ref_dir,
                                                      measure_start, measure_end,
                                                      args.tolerance).result()
        timing(movie, f"measure-{name}", time.monotonic() - measure_started)
        cleanup_started = time.monotonic()
        if not args.keep_frames:
            shutil.rmtree(game_dir / "frames", ignore_errors=True)
        timing(movie, f"game-cleanup-{name}", time.monotonic() - cleanup_started)
        if args.equal_map:
            Path(args.equal_map).mkdir(parents=True, exist_ok=True)
            (Path(args.equal_map) / f"{movie}-{name}.txt").write_text(
                f"{movie} {name} {measure_length} {marks}\n")
        _, equal_floor, within_floor, beyond, _ = configs[name][movie]
        if beyond:
            lines.append(f"{movie} {name}: movie={measure_length} equal={equal} (floor {equal_floor}) "
                         f"beyond={length - measure_end} no_trap=yes")
        else:
            range_note = f" range={measure_start}-{measure_end}" if measure_start else ""
            lines.append(f"{movie} {name}: frames={measure_length} equal={equal} (floor {equal_floor}) "
                         f"within{args.tolerance}px={within} (floor {within_floor}) worst={worst}px{range_note}")
        results[name] = f"{movie}:{equal}/{measure_length}"
        if equal < equal_floor:
            failures.append(f"{name} {movie} equal {equal} < {equal_floor}")
        if within < within_floor:
            failures.append(f"{name} {movie} within {within} < {within_floor}")
    keep_started = time.monotonic()
    reference.keep(needed)
    if not args.keep_frames:
        shutil.rmtree(reference.ref_dir / "frames", ignore_errors=True)
    timing(movie, "keep-and-cleanup", time.monotonic() - keep_started)
    timing(movie, "total", time.monotonic() - started)
    return lines, failures, results, reference.events


def failing_pins(failures, configs):
    pins = {}
    for failure in failures:
        text = one_line(failure)
        config = movie = None
        words = text.split()
        if len(words) >= 4 and words[0] in configs and words[2] in ("equal", "within"):
            config, movie = words[0], words[1]
        elif ": game (" in text:
            movie, rest = text.split(": game (", 1)
            config = rest.split(")", 1)[0]
        if not movie or movie not in configs.get(config, {}):
            continue
        frames, _, _, beyond, _ = configs[config][movie]
        why = text
        if beyond and "trap-only-beyond" not in why.split():
            why += " (trap-only-beyond)"
        pins.setdefault((movie, config, frames), why)
    return [f"pin: {movie} {config} {frames} {one_line(why)}"
            for (movie, config, frames), why in pins.items()]


def main():
    args = parse_args()
    if args.movie and any(not movie for movie in args.movie):
        print("FAIL: check-ref-pictures MOVIE is empty")
        return 1
    floors = parse_floor_files(args.floors, args.config)
    plan_meta = None
    if args.plan:
        plan = load_plan(args.plan)
        plan_meta = load_plan_meta(args.plan)
        if not plan:
            print(f"FAIL: check-ref-pictures the plan {args.plan} has no entry")
            return 1
        configs = {name: entries for name, entries in plan.items()
                   if not args.config or name in args.config}
    else:
        configs = {name: {movie: (movie_frames(movie), equal, within, False, 0)
                          for movie, (equal, within) in entries.items()}
                   for name, entries in floors.items()}
    movies = args.movie or sorted(set().union(*(set(f) for f in configs.values())))
    if not movies:
        print("FAIL: check-ref-pictures no movie to compare")
        return 1
    cache = None if args.no_cache else CaptureCache(args.cache)
    slots = Slots(args.jobs)
    results = {name: [] for name in configs}
    failures = []
    outcomes = {}
    done = {movie: threading.Event() for movie in movies}

    with ProcessPoolExecutor(max_workers=max(1, min(args.jobs, len(movies) * max(1, len(configs))))) as pool:
        def worker(movie):
            try:
                outcomes[movie] = process_movie(args, configs, cache, slots, pool, movie)
            except Exception as error:  # noqa: BLE001 - one movie's failure must not hide the rest
                outcomes[movie] = ([], [str(error)], {}, [])
            finally:
                done[movie].set()

        def planned_frames(movie):
            return max((entries[movie][0] for entries in configs.values() if movie in entries), default=0)

        for movie in sorted(movies, key=planned_frames, reverse=True):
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
    suffix = sample_suffix(plan_meta)
    default_label = args.label or "check-ref-pictures"
    label = plan_meta.get("target", default_label) if plan_meta else default_label
    if failures:
        detail = "; ".join(one_line(failure) for failure in failures)
        append_sample(plan_meta, False, detail)
        print(f"FAIL: {label} " + detail + suffix)
        if plan_meta is not None:
            for line in failing_pins(failures, configs):
                print(line)
        return 1
    append_sample(plan_meta, True)
    print(f"PASS: {label} "
          + " ".join(f"{name}={','.join(found)}" for name, found in results.items()) + suffix)
    return 0


if __name__ == "__main__":
    sys.exit(main())
