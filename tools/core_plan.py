#!/usr/bin/env python3
"""The replays one run of check-ref-pictures makes: the coverage core, a stratified
random sample and the pinned regressions, each with the floors of its prefix
(docs/notes/test_speed.md, "Core, sample and pinned regressions").

    core_plan.py plan [--seed S] [--sample-frames N] [--out FILE]
                      [--core FILE] [--pinned FILE|none] [--configs held,sound] [--title CHECK]
    core_plan.py merge-map DIR          equal-map files of a whole-corpus run -> stdout

A replay starts at frame 0 until snapshots exist, so every segment is a prefix
(movie, configuration, frames).  The plan holds one prefix per movie and
configuration: the longest of its core segment, its sampled windows and its pins.

core      tests/infra/core_segments.txt (tools/segment_coverage.py select): together
          these prefixes execute every instruction, function, hardware access,
          indirect transfer, branch direction and scene the corpus executes.
sample    windows of WINDOW frames not inside the core, drawn without replacement:
          first one per stratum (configuration x movie origin x scene) in random
          order, then uniformly, until the extra frames reach --sample-frames.  The
          seed is SAMPLE_SEED, else --seed, else random; it is printed so any run
          can be repeated.
pinned    tests/infra/pinned.txt: prefixes that once trapped or diverged; always run.

check-hand plans the same way with its own core (tools/segment_coverage.py cover of
the shipped functions), no pins and the sound configuration only.

Floors come from tests/infra/equal_frames.txt, the per-frame result of the last
landed whole-corpus run (`./dev soak` writes it): a prefix must keep at least the
equal and near frames that run had inside it.  Frames past the map (a pin longer
than the corpus movie) carry no picture floor; the replay must still run to its
end without a trap.
"""

import argparse
import hashlib
import json
import os
import random
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INFRA = ROOT / "tests" / "infra"
CORE = INFRA / "core_segments.txt"
PINNED = INFRA / "pinned.txt"
EQUAL = INFRA / "equal_frames.txt"
STRATA = INFRA / "core_strata.txt"
FLOOR_FILES = (("held", ROOT / "tests" / "ref_pictures" / "floors.txt"),
               ("sound", ROOT / "tests" / "ref_pictures" / "floors_sound.txt"))
WINDOW = 600
CONFIGS = ("held", "sound")


def table(path, width):
    rows = []
    if not Path(path).exists():
        return rows
    for number, line in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        text = line.split("#", 1)[0].strip()
        if not text:
            continue
        fields = text.split(None, width - 1)
        if len(fields) < width:
            raise SystemExit(f"{path}:{number}: want {width} fields")
        rows.append(fields)
    return rows


def movie_frames(movie):
    for line in (ROOT / "movies" / f"{movie}.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("# frames:"):
            return int(line.split()[2])
    return 3000


def origin(movie):
    if movie.startswith("user_"):
        return "owner"
    if (ROOT / "movies" / f"{movie}.script.txt").exists():
        return "scripted"
    return "recorded"


def load_equal(path=EQUAL):
    """{(movie, config): 'eeewx...'}"""
    marks = {}
    for movie, config, length, rle in table(path, 4):
        text = "".join(mark * int(count) for mark, count in
                       (re.match(r"([ewx])(\d+)$", item).groups() for item in rle.split()))
        if len(text) != int(length):
            raise SystemExit(f"{path}: {movie} {config}: run lengths add to {len(text)}, not {length}")
        marks[(movie, config)] = text
    failures = []
    for config, floor_path in FLOOR_FILES:
        if not Path(floor_path).exists():
            continue
        for movie, line in enumerate(Path(floor_path).read_text(encoding="utf-8").splitlines(), 1):
            text = line.split("#", 1)[0].strip()
            if not text:
                continue
            fields = text.split()
            if len(fields) != 3:
                raise SystemExit(f"{floor_path}:{movie}: want MOVIE EQUAL WITHIN")
            name, equal_floor, _ = fields
            marks_text = marks.get((name, config))
            if marks_text is None:
                failures.append(f"{name} {config}: in floor file but absent from the map")
            elif marks_text.count("e") < int(equal_floor):
                failures.append(f"{name} {config}: map equal {marks_text.count('e')} below floor {equal_floor}")
    if failures:
        print("FAIL: core_plan " + "; ".join(failures), file=sys.stderr)
        raise SystemExit(1)
    return marks


def load_strata(path=STRATA):
    """{(movie, config, window): scene} from tools/segment_coverage.py strata."""
    return {(m, c, int(w)): scene for m, c, w, scene in table(path, 4)}


def floors(marks, frames, start=0):
    inside = marks[start:frames]
    return inside.count("e"), inside.count("e") + inside.count("w")


def draw_sample(windows, corpus, base_prefix, seed, sample_frames):
    rng = random.Random(seed)
    order = list(windows)
    rng.shuffle(order)
    seen, first, rest = set(), [], []
    for window in order:
        (first if window[3] not in seen else rest).append(window)
        seen.add(window[3])
    prefix = dict(base_prefix)
    sampled, extra = [], 0
    for movie, config, index, stratum in first + rest:
        end = min((index + 1) * WINDOW, corpus[(movie, config)])
        key = (movie, config)
        cost = max(0, end - prefix.get(key, 0))
        if extra + cost > sample_frames:
            continue
        extra += cost
        sampled.append((movie, config, index, stratum))
        if end > prefix.get(key, 0):
            prefix[key] = end
    return sampled, extra, prefix


def plan_stats(args, corpus, base_prefix, windows):
    core_path = Path(args.core)
    core_bytes = core_path.read_bytes() if core_path.exists() else b""
    if args.pinned == "none":
        pins_bytes = b"none"
    else:
        pins_path = Path(args.pinned)
        pins_bytes = pins_path.read_bytes() if pins_path.exists() else b""
    strata_bytes = STRATA.read_bytes() if STRATA.exists() else b""
    equal_bytes = EQUAL.read_bytes() if EQUAL.exists() else b""
    outside_bytes = b"".join(
        Path(path).read_bytes() if Path(path).exists() else b""
        for path in args.outside_core
    )
    key_material = b"\0".join([
        Path(__file__).read_bytes(),
        equal_bytes,
        pins_bytes,
        core_bytes,
        strata_bytes,
        outside_bytes,
        "\n".join(args.outside_core).encode(),
        repr(sorted(corpus.items())).encode(),
        str(args.sample_frames).encode(),
        args.configs.encode(),
        str(getattr(args, "frame_range", None)).encode(),
    ])
    key = hashlib.sha256(key_material).hexdigest()
    cache_dir = ROOT / "build" / "cache"
    cache_path = cache_dir / "core_plan_stats.json"
    try:
        cached = json.loads(cache_path.read_text(encoding="utf-8"))
        if cached.get("key") == key:
            return cached["stats"]
    except (OSError, ValueError, KeyError):
        pass
    window_ends = [(m, c, i, min((i + 1) * WINDOW, corpus[(m, c)]))
                   for m, c, i, _ in windows]
    counts = [0] * len(windows)
    for seed in range(1, 201):
        _, _, prefix = draw_sample(windows, corpus, base_prefix, seed, args.sample_frames)
        for pos, (movie, config, index, end) in enumerate(window_ends):
            if end <= prefix.get((movie, config), 0):
                counts[pos] += 1
    if counts:
        worst_pos = min(range(len(counts)), key=lambda pos: (counts[pos], pos))
        worst = {
            "k": counts[worst_pos],
            "movie": windows[worst_pos][0],
            "config": windows[worst_pos][1],
            "window": windows[worst_pos][2],
        }
        median = sorted(counts)[len(counts) // 2]
    else:
        worst = {"k": 0, "movie": "-", "config": "-", "window": 0}
        median = 0
    stats = {"worst": worst, "median": median}
    try:
        cache_dir.mkdir(parents=True, exist_ok=True)
        tmp = cache_path.with_suffix(f".tmp{os.getpid()}")
        tmp.write_text(json.dumps({"key": key, "stats": stats}, sort_keys=True) + "\n",
                       encoding="utf-8")
        os.replace(tmp, cache_path)
    except OSError:
        pass
    return stats


def plan(args):
    seed = None if args.sample_frames == 0 else int(
        os.environ.get("SAMPLE_SEED") or args.seed or random.SystemRandom().randrange(1, 10 ** 9))
    marks = load_equal()
    strata = load_strata()
    configs = args.configs.split(",")
    frame_range = None
    if getattr(args, "frame_range", None):
        start_text, sep, end_text = args.frame_range.partition(":")
        try:
            frame_start, frame_end = int(start_text), int(end_text)
        except ValueError:
            print(f"FAIL: core_plan bad --range {args.frame_range}: want START:END", file=sys.stderr)
            return 1
        if not sep or frame_start < 0 or frame_end <= frame_start:
            print(f"FAIL: core_plan bad --range {args.frame_range}: want 0 <= START < END", file=sys.stderr)
            return 1
        if args.sample_frames != 0 or args.pinned != "none":
            print("FAIL: core_plan --range is for a plan with --sample-frames 0 --pinned none", file=sys.stderr)
            return 1
        frame_range = (frame_start, frame_end)
    corpus = {(m, c): movie_frames(m) for m, c in marks if c in configs}
    prefix = {}
    reasons = {}
    requires = {}
    core_starts = {}

    def want(movie, config, frames, why, exempt=False):
        key = (movie, config)
        if frames > prefix.get(key, 0):
            prefix[key] = frames
        if not exempt:
            requires[key] = max(requires.get(key, 0), frames)
        reasons.setdefault(key, []).append(why)

    core = table(args.core, 3)
    ranged_core = []
    for movie, config, frames in core:
        end = int(frames)
        start = 0
        if frame_range:
            start, range_end = frame_range
            if range_end > end:
                print(f"FAIL: core_plan --range {frame_range[0]}:{frame_range[1]} exceeds "
                      f"core segment {movie} {config} {frames}", file=sys.stderr)
                return 1
            end = range_end
            core_starts[(movie, config)] = start
        ranged_core.append((movie, config, end))
        want(movie, config, end, "core")
    core = ranged_core
    pins = [] if args.pinned == "none" else table(args.pinned, 4)
    pin_failures = []
    for movie, config, frames, why in pins:
        try:
            past_corpus = int(frames) > movie_frames(movie)
        except OSError:
            past_corpus = False
        tokens = why.split()
        beyond = "trap-only-beyond" in tokens
        if past_corpus and not beyond:
            pin_failures.append(f"{movie} {config}: pin past movie frames needs trap-only-beyond")
        trap_only = "trap-only" in tokens or beyond
        if beyond:
            reason = "pinned trap-only-beyond"
        elif trap_only:
            reason = "pinned trap-only"
        else:
            reason = "pinned"
        want(movie, config, int(frames), reason, exempt=trap_only)

    outside = {}
    for path in args.outside_core:
        for movie, config, frames in table(path, 3):
            key = (movie, config)
            outside[key] = max(outside.get(key, 0), int(frames))
    windows = []
    for (movie, config), length in sorted(corpus.items()):
        for index in range((length + WINDOW - 1) // WINDOW):
            end = min((index + 1) * WINDOW, length)
            if end <= prefix.get((movie, config), 0):
                continue
            if end <= outside.get((movie, config), 0):
                continue
            scene = strata.get((movie, config, index), "-")
            windows.append((movie, config, index, (config, origin(movie), scene)))
    base_prefix = dict(prefix)
    never_sampled = []
    for movie, config, index, _ in windows:
        end = min((index + 1) * WINDOW, corpus[(movie, config)])
        if max(0, end - base_prefix.get((movie, config), 0)) > args.sample_frames:
            never_sampled.append((movie, config, index))
    sampled, extra, prefix = draw_sample(windows, corpus, prefix, seed, args.sample_frames)
    for movie, config, index, _ in sampled:
        reasons.setdefault((movie, config), []).append(f"sample w{index}")

    failures = list(pin_failures)
    for (movie, config), frames in sorted(prefix.items()):
        needed = requires.get((movie, config), 0)
        known = marks.get((movie, config))
        if needed == 0:
            continue
        if known is None:
            failures.append(f"{movie} {config}: no per-frame map entry")
        elif len(known) < needed:
            failures.append(f"{movie} {config}: map has {len(known)} frames, plan needs {needed}")
    if failures:
        print("FAIL: core_plan " + "; ".join(failures), file=sys.stderr)
        return 1

    total_windows = len(windows)
    strata_count = len({w[3] for w in windows})
    n = len(sampled)
    corpus_frames = sum(corpus.values())
    core_frames = sum(int(f) - core_starts.get((m, c), 0) for m, c, f in core)
    planned = sum(prefix.values())
    stats = plan_stats(args, corpus, base_prefix, windows)
    worst = stats["worst"]
    worst_fraction = "under 1/200" if worst["k"] == 0 else f"{worst['k']}/200"
    worst_text = (f"{worst_fraction} ({worst['movie']}/{worst['config']}/{worst['window']})")
    seed_field = "" if seed is None else f"seed={seed} "
    lines = [f"# {args.title} plan: {seed_field}window={WINDOW}",
             f"# meta: target={args.title} {seed_field}replayed={planned} "
             f"corpus_frames={corpus_frames} worst_window={worst['k']}/200",
             "# MOVIE CONFIG FRAMES EQUAL_FLOOR WITHIN_FLOOR  # why"]
    for (movie, config), frames in sorted(prefix.items()):
        known = marks.get((movie, config), "")
        start = core_starts.get((movie, config), 0)
        equal, within = floors(known, frames, start)
        fields = f"{movie} {config} {frames} {equal} {within}"
        if start:
            fields += f" {start}"
        lines.append(f"{fields}  # {', '.join(reasons[(movie, config)])}")
    text = "\n".join(lines) + "\n"
    if args.out:
        Path(args.out).write_text(text)
    else:
        sys.stdout.write(text)

    summary = (f"plan: {seed_field}core={len(core)} segments ({core_frames} frames) "
               f"sample={n} windows of {total_windows} outside the core in {strata_count} strata "
               f"(+{extra} frames) pinned={len(pins)} replayed={planned} of {corpus_frames} corpus frames; "
               f"worst_window={worst_text} median_window={stats['median']}/200 "
               f"never_sampled={len(never_sampled)}")
    if never_sampled:
        summary += " first_never=" + " ".join(f"{m}/{c}/{w}" for m, c, w in never_sampled[:3])
    summary += (f"; a defect visible only in the worst sampled window is replayed by one run in about "
                f"{worst_fraction} of runs (measured on 200 planner seeds; windows listed as "
                f"never_sampled are replayed only by the whole corpus "
                f"(./dev suites-record WHOLE_CORPUS=1 or ./dev check-ref-pictures-corpus) and soak)")
    print(summary, file=sys.stderr)
    return 0


def pin_command(args):
    movie, config, frames = args.movie, args.config, args.frames
    why = " ".join(args.why).strip()
    if not (ROOT / "movies" / f"{movie}.txt").is_file():
        print(f"FAIL: core_plan pin unknown movie {movie}", file=sys.stderr)
        return 1
    if config not in CONFIGS:
        print(f"FAIL: core_plan pin unknown configuration {config}", file=sys.stderr)
        return 1
    if not why:
        print("FAIL: core_plan pin needs a reason", file=sys.stderr)
        return 1
    marks = load_equal()
    known = marks.get((movie, config))
    marker = "trap-only-beyond" in why.split()
    if (known is None or frames > len(known)) and not marker:
        print(f"FAIL: core_plan pin {movie} {config} {frames} is outside the map "
              "and needs trap-only-beyond", file=sys.stderr)
        return 1
    pinned_path = Path(args.pinned)
    existing = [] if not pinned_path.exists() else table(pinned_path, 4)
    for existing_movie, existing_config, existing_frames, _ in existing:
        if (existing_movie, existing_config, int(existing_frames)) == (movie, config, frames):
            print(f"FAIL: core_plan pin {movie} {config} {frames} already exists",
                  file=sys.stderr)
            return 1
    if pinned_path.exists() and pinned_path.read_text(encoding="utf-8") and \
            not pinned_path.read_text(encoding="utf-8").endswith("\n"):
        with pinned_path.open("a", encoding="utf-8") as handle:
            handle.write("\n")
    with pinned_path.open("a", encoding="utf-8") as handle:
        handle.write(f"{movie} {config} {frames} {why}\n")
    print(f"pinned: {movie} {config} {frames} {why}")
    return 0


def merge_map(args):
    lines = ["# Per-frame result of the last landed whole-corpus check-ref-pictures run, per movie",
             "# and configuration: e = equal, w = within the tolerance, x = different (run lengths).",
             "# Written by ./dev soak (tools/core_plan.py merge-map); updated by the integrator only."]
    for path in sorted(Path(args.directory).glob("*.txt")):
        lines.append(path.read_text(encoding="utf-8").strip())
    sys.stdout.write("\n".join(lines) + "\n")
    return 0


def main(argv):
    if argv and argv[0] == "pin":
        pin_parser = argparse.ArgumentParser(prog="core_plan.py pin")
        pin_parser.add_argument("movie")
        pin_parser.add_argument("config")
        pin_parser.add_argument("frames", type=int)
        pin_parser.add_argument("why", nargs="+")
        pin_parser.add_argument("--pinned", default=str(PINNED))
        return pin_command(pin_parser.parse_args(argv[1:]))
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    p_plan = sub.add_parser("plan")
    p_plan.add_argument("--seed", type=int)
    p_plan.add_argument("--sample-frames", type=int, default=12000)
    p_plan.add_argument("--out")
    p_plan.add_argument("--core", default=str(CORE))
    p_plan.add_argument("--outside-core", action="append", default=[])
    p_plan.add_argument("--pinned", default=str(PINNED))
    p_plan.add_argument("--configs", default=",".join(CONFIGS))
    p_plan.add_argument("--range", dest="frame_range", help="START:END frame range for core")
    p_plan.add_argument("--title", default="check-ref-pictures")
    p_merge = sub.add_parser("merge-map")
    p_merge.add_argument("directory")
    args = parser.parse_args(argv)
    return plan(args) if args.command == "plan" else merge_map(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
