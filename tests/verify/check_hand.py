#!/usr/bin/env python3
"""check-hand: every hand-written function in the game, checked end to end.

Run by `./dev check-hand` after `build`, inside the heavy lock:

1. every shipped file is byte for byte the verified one (hand_accept.py
   check-shipped) and the leaf verifier passes on the shipped directory;
2. ristar-decomp-trace-defer and the exact ristar-trace-defer use their
   translations' own deferral sets;
3. the decompiled build and the exact build (pure translation) write identical
   hashes.txt on every movie under movies/, or, with --plan, on the prefixes
   the plan lists (tools/core_plan.py: those covering everything the corpus
   executes inside the shipped functions plus a seeded stratified sample;
   `./dev soak` runs every movie whole);
4. the decompiled trace build traced against the rig with the decompiled
   deferral set is equal record for record, with time, on idle and level1;
5. the trace build counts, per movie (or planned prefix), how often each function ran, how many
   interrupts were accepted at its sync points and how many abandoned its
   frame; the exact trace build must give the same counts.

The last line is `PASS: check-hand functions=<n> executed=<n>
never_executed=<n> readability_debt=<n>`; the debt is the number of shipped
functions on src/game/hand/readability_debt.txt, each of which the leaf
verifier passes only while it breaks exactly its listed rules.  A function no movie executes has only the leaf
verifier as evidence; it is named.
"""

import argparse
import concurrent.futures
import datetime
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools"))

import hand_accept  # noqa: E402
from run_jobs import Slots  # noqa: E402

BUILD = os.path.join(ROOT, "build")
ROM = os.path.join(ROOT, "rom", "ristar.md")
WORK = os.path.join(BUILD, "check-hand")
DECOMP_SET = os.path.join(BUILD, "gen-decomp", "deferred.txt")
GAME_SET = os.path.join(BUILD, "gen", "deferred.txt")
HAND_HEADLESS = os.path.join(BUILD, "ristar-decomp-headless")
NOHAND_HEADLESS = os.path.join(BUILD, "ristar-headless")
HAND_TRACE = os.path.join(BUILD, "ristar-decomp-trace")
NOHAND_TRACE = os.path.join(BUILD, "ristar-trace")
TRACE_MOVIES = (("idle", 3000), ("level1", 3600))
SLOTS = Slots()
PLAN = {}
PLAN_META = {}


class CheckError(Exception):
    pass


def one_line(text):
    return "; ".join(line.strip() for line in str(text).splitlines() if line.strip())


def sample_suffix(meta):
    keys = ("target", "seed", "replayed", "corpus_frames", "worst_window")
    if not meta or any(key not in meta for key in keys):
        return ""
    return (" seed={seed} replayed={replayed} of {corpus_frames} "
            "worst_window={worst_window} "
            'replay="SAMPLE_SEED={seed} ./dev {target}"').format(**meta)


def append_sample(meta, passed, detail=""):
    keys = ("target", "seed", "replayed", "corpus_frames")
    if not meta or any(key not in meta for key in keys):
        return
    line = ("%s %s seed=%s replayed=%s of %s " % (
        datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
        meta["target"], meta["seed"], meta["replayed"], meta["corpus_frames"]))
    line += "PASS" if passed else "FAIL " + one_line(detail)
    path = os.path.join(ROOT, "build", "test-times", "samples.txt")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "a", encoding="utf-8") as handle:
        handle.write(line + "\n")


def fail(reason):
    detail = one_line(reason)
    append_sample(PLAN_META, False, detail)
    print("FAIL: check-hand %s%s" % (detail, sample_suffix(PLAN_META)))
    return 1


def movie_frames(name):
    if name in PLAN:
        return PLAN[name]
    return whole_frames(name)


def whole_frames(name):
    with open(os.path.join(ROOT, "movies", name + ".txt"), "r",
              encoding="utf-8") as handle:
        for line in handle:
            match = re.match(r"#\s*frames:\s*(\d+)", line)
            if match:
                return int(match.group(1))
    return 3000


def all_movies():
    return sorted(name[:-4] for name in os.listdir(os.path.join(ROOT, "movies"))
                  if name.endswith(".txt") and not name.endswith(".script.txt"))


def load_plan(path):
    """{movie: frames} of the sound configuration from a tools/core_plan.py plan."""
    plan = {}
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            if line.startswith("#"):
                if not line.startswith("# meta:"):
                    print(line.strip("# \n"))
                continue
            fields = line.split("#", 1)[0].split()
            if fields and fields[1] == "sound":
                plan[fields[0]] = int(fields[2])
    return plan


def load_plan_meta(path):
    meta = {}
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            if line.startswith("# meta:"):
                for token in line[len("# meta:"):].split():
                    key, sep, value = token.partition("=")
                    if sep:
                        meta[key] = value
            elif line.startswith("# ") and " plan: seed=" in line and "target" not in meta:
                meta["target"] = line[2:].split(" plan: seed=", 1)[0]
    for key in ("seed", "replayed", "corpus_frames"):
        if key in meta:
            meta[key] = int(meta[key])
    return meta


def read_text(path):
    with open(path, "r", encoding="ascii") as handle:
        return handle.read()


def check_sets():
    decomp = read_text(DECOMP_SET)
    exact = read_text(GAME_SET)
    for path, expected, source in (
            (os.path.join(BUILD, "ristar-decomp-trace-defer.set"), decomp,
             "build/gen-decomp/deferred.txt"),
            (os.path.join(BUILD, "ristar-trace-defer.set"), exact,
             "build/gen/deferred.txt")):
        if read_text(path) != expected:
            raise CheckError("%s is not %s; rebuild without DEFER"
                             % (os.path.relpath(path, ROOT), source))
    return decomp.count("\n")


def run_game(binary, movie, out, env=None):
    if os.path.isdir(out):
        shutil.rmtree(out)
    os.makedirs(out)
    result = subprocess.run(
        [binary, "--rom", ROM, "--movie",
         os.path.join(ROOT, "movies", movie + ".txt"), "--out", out,
         "--frames", str(movie_frames(movie))],
        capture_output=True, text=True, env=env)
    last = (result.stderr.strip().splitlines() or [""])[-1]
    return result.returncode, last


def longest_first(function, items, frames):
    """function over items, the longest started first, the results in items' order."""
    with concurrent.futures.ThreadPoolExecutor(SLOTS.parallel) as pool:
        futures = {index: pool.submit(function, items[index])
                   for index in sorted(range(len(items)), key=lambda i: -frames(items[i]))}
        return [futures[index].result() for index in range(len(items))]


def run_held(binary, movie, out, env=None):
    with SLOTS.hold(150, movie_frames(movie), "check-hand:%s" % os.path.relpath(out, WORK)):
        return run_game(binary, movie, out, env)


def compare_movie(movie):
    hand_out = os.path.join(WORK, "runs", movie, "hand")
    nohand_out = os.path.join(WORK, "runs", movie, "nohand")
    with concurrent.futures.ThreadPoolExecutor(2) as pair:
        hand_run = pair.submit(run_held, HAND_HEADLESS, movie, hand_out)
        nohand_run = pair.submit(run_held, NOHAND_HEADLESS, movie, nohand_out)
        hand, nohand = hand_run.result(), nohand_run.result()
    hand_lines = read_text(os.path.join(hand_out, "hashes.txt")).splitlines()
    nohand_lines = read_text(os.path.join(nohand_out, "hashes.txt")).splitlines()
    frames = len(hand_lines) - 1
    if hand != nohand:
        return movie, False, "exit/last stderr differ: hand %r nohand %r" % (
            hand, nohand)
    for index, (a, b) in enumerate(zip(hand_lines, nohand_lines)):
        if a != b:
            return movie, False, "first different hashes line %d: hand %r nohand %r" % (
                index, a, b)
    if len(hand_lines) != len(nohand_lines):
        return movie, False, "frame counts differ: %d vs %d" % (
            len(hand_lines) - 1, len(nohand_lines) - 1)
    trap = "" if hand[0] == 0 else " exit=%d (%s)" % hand
    prefix = "" if movie_frames(movie) == whole_frames(movie) else " (planned prefix of %d)" % whole_frames(movie)
    return movie, True, "frames=%d/%d equal in all six columns%s%s" % (
        frames, movie_frames(movie), prefix, trap)


def trace_compare_with(movie, frames, defer):
    trace_game = "build/ristar-decomp-trace-defer" if defer else "build/ristar-decomp-trace"
    command = ["make", "--no-print-directory", "trace-compare", "MOVIE=" + movie,
               "FRAMES=%d" % frames, "TRACE_CYCLES=1", "DEFER=" + defer,
               "TRACE_GAME=" + trace_game]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    lines = [line for line in (result.stdout + result.stderr).splitlines()
             if line.strip() and not line.startswith("make")]
    detail = [line for line in lines if line.startswith("trace:")]
    verdict = [line for line in lines if line.startswith(("PASS:", "FAIL:"))]
    last = verdict[-1] if verdict else (lines[-1] if lines else "")
    return result.returncode, last, detail, " ".join(command)


def trace_compare(movie, frames):
    return trace_compare_with(movie, frames, DECOMP_SET)


def trace_compare_held(movie, frames):
    with SLOTS.hold(400, frames, "check-hand:trace-%s" % movie, cpu=2):
        return trace_compare(movie, frames)


def count_run(binary, movie, points_file, tag):
    out = os.path.join(WORK, "counts", movie, tag)
    counts_path = out + ".counts"
    env = dict(os.environ, RISTAR_COUNT_PCS=points_file,
               RISTAR_COUNT_OUT=counts_path)
    code, last = run_held(binary, movie, out, env)
    counts = {}
    if os.path.exists(counts_path):
        for line in read_text(counts_path).splitlines():
            pc, records, interrupts, unwinds = line.split()
            counts[int(pc, 16)] = (int(records), int(interrupts), int(unwinds))
    return movie, tag, code, last, counts


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--movies", help="space-separated subset of movies/")
    parser.add_argument("--plan", help="tools/core_plan.py plan: replay only its sound prefixes")
    args = parser.parse_args(argv)
    if args.plan:
        PLAN.update(load_plan(args.plan))
        PLAN_META.update(load_plan_meta(args.plan))
    movies = args.movies.split() if args.movies else sorted(PLAN) if args.plan else all_movies()
    os.makedirs(WORK, exist_ok=True)

    try:
        lines = hand_accept.check_shipped(quiet=True)
    except hand_accept.AcceptError as error:
        return fail(str(error).replace("\n", " "))
    print("shipped: %d function(s), every file equal to its verified bytes"
          % len(lines))
    try:
        changes = hand_accept.names_check(lines)
    except (OSError, hand_accept.AcceptError) as error:
        return fail("names identity: %s" % error)
    if changes:
        for change in changes:
            print(change)
        return fail(changes[0])
    print("names: every name a shipped function uses has its accepted value "
          "in build/gen/names.h")

    debt = hand_accept.read_readability_debt()
    for address, rules in sorted(debt.items()):
        print("readability debt: %06X breaks %s (%s)"
              % (address, ",".join(rules),
                 hand_accept.relative(hand_accept.READABILITY_DEBT)))
    def verify_one(address):
        with SLOTS.hold(200, label="check-hand:verify-%06X" % address):
            try:
                return hand_accept.run_verify_leaf(
                    address, hand_accept.function_dir(address), "check-hand"), None
            except hand_accept.AcceptError as error:
                return None, str(error).splitlines()[0]

    with concurrent.futures.ThreadPoolExecutor(SLOTS.parallel) as pool:
        verdicts = list(pool.map(verify_one, sorted(lines)))
    for verdict, error in verdicts:
        if error is not None:
            return fail(error)
        print(verdict)

    try:
        deferred = check_sets()
    except (OSError, CheckError) as error:
        return fail(str(error))
    print("deferral set: build/gen-decomp/deferred.txt, %d addresses, used by "
          "ristar-decomp-trace-defer; exact set build/gen/deferred.txt" % deferred)

    # The rig traces write build/trace/<movie>, apart from the compare runs, so they
    # start now and are reported in their place below.
    traces = concurrent.futures.ThreadPoolExecutor(len(TRACE_MOVIES))
    trace_runs = [traces.submit(trace_compare_held, movie, frames) for movie, frames in TRACE_MOVIES]
    results = longest_first(compare_movie, movies, movie_frames)
    for movie, ok, detail in results:
        print("decomp vs exact %s: %s" % (movie, detail))
    bad = [movie for movie, ok, _ in results if not ok]
    if bad:
        return fail("decompiled build differs from the exact build on %s"
                    % " ".join(bad))

    for (movie, frames), run in zip(TRACE_MOVIES, trace_runs):
        code, last, detail, command_text = run.result()
        print("trace %s command: %s" % (movie, command_text))
        for line in detail:
            print("trace %s: %s" % (movie, line))
        print("trace %s %d frames DEFER=build/gen-decomp/deferred.txt: %s"
              % (movie, frames, last))
        if code != 0 or not last.startswith("PASS: trace-compare"):
            return fail("trace-compare %s against the rig: %s" % (movie, last))

    if deferred:
        empty = os.path.join(WORK, "empty-set.txt")
        open(empty, "w").close()
        verdict = None
        for movie, frames in (("idle", 600),) + TRACE_MOVIES[1:]:
            code, last, _, _ = trace_compare_with(movie, frames, empty)
            if code != 0 and "FAIL: trace-compare" in last:
                verdict = "FAIL as required (%s %d frames: %s)" % (movie, frames, last)
                break
            if code != 0:
                return fail("negative test on %s did not run: %s" % (movie, last))
        if verdict is None:
            verdict = "vacuous: no deferred address executed in idle 600 or level1"
        print("negative test, game built for build/gen/deferred.txt against "
              "the rig with an empty set: %s" % verdict)

    points_file = os.path.join(WORK, "sync_points.txt")
    entries = {}
    with open(points_file, "w", encoding="ascii", newline="\n") as handle:
        points = set()
        for address, line in lines.items():
            for point in (address,) + line.sync:
                entries[point] = address
                points.add(point)
        handle.write("".join("%06X\n" % point for point in sorted(points)))
    jobs = [(binary, movie, tag) for movie in movies
            for binary, tag in ((HAND_TRACE, "hand"), (NOHAND_TRACE, "nohand"))]
    runs = longest_first(lambda job: count_run(job[0], job[1], points_file, job[2]),
                         jobs, lambda job: movie_frames(job[1]))
    by_run = {(movie, tag): counts for movie, tag, _, _, counts in runs}
    exits = {(movie, tag): (code, last) for movie, tag, code, last, _ in runs}
    for movie, tag, code, last, counts in runs:
        if code != 0:
            print("trace build %s %s exit=%d %s" % (tag, movie, code, last))
    for movie in movies:
        if exits[(movie, "hand")] != exits[(movie, "nohand")]:
            return fail("the decompiled and exact trace builds end differently "
                        "on %s: %r vs %r" % (movie, exits[(movie, "hand")],
                                             exits[(movie, "nohand")]))
        if by_run[(movie, "hand")] != by_run[(movie, "nohand")]:
            return fail("sync-point counts differ between the decompiled and "
                        "exact trace builds on %s" % movie)

    executed = []
    never = []
    for address in sorted(lines):
        cells = []
        total = 0
        for movie in movies:
            counts = by_run[(movie, "hand")]
            records, _, unwinds = counts.get(address, (0, 0, 0))
            calls = records + unwinds
            interrupts = sum(counts.get(point, (0, 0, 0))[1]
                             for point, owner in entries.items()
                             if owner == address)
            unwound = sum(counts.get(point, (0, 0, 0))[2]
                          for point, owner in entries.items()
                          if owner == address)
            total += calls
            cell = "%s=%d" % (movie, calls)
            if interrupts or unwound:
                cell += "(irq=%d,unwound=%d)" % (interrupts, unwound)
            cells.append(cell)
        print("executions %06X %s" % (address, " ".join(cells)))
        (executed if total else never).append(address)
    for address in never:
        print("never executed: %06X (the leaf verifier is its only evidence)"
              % address)
    append_sample(PLAN_META, True)
    print("PASS: check-hand functions=%d executed=%d never_executed=%d "
          "readability_debt=%d%s" % (len(lines), len(executed), len(never),
                                     len(debt), sample_suffix(PLAN_META)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
