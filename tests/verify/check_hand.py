#!/usr/bin/env python3
"""check-hand: every hand-written function in the game, checked end to end.

Run by `./dev check-hand` after `build`, inside the heavy lock:

1. every shipped file is byte for byte the verified one (hand_accept.py
   check-shipped) and the leaf verifier passes on the shipped directory;
2. ristar-trace-defer and the no-hand build use the game's own deferral set;
3. the hand build and the no-hand build (translated bodies, run-time deferral
   of the same set) write identical hashes.txt on every movie under movies/;
4. the game traced against the rig with that set is equal record for record,
   with time, on idle and level1;
5. the trace build counts, per movie, how often each function ran, how many
   interrupts were accepted at its sync points and how many abandoned its
   frame; the no-hand trace build must give the same counts.

The last line is `PASS: check-hand functions=<n> executed=<n>
never_executed=<n> readability_debt=<n>`; the debt is the number of shipped
functions on src/game/hand/readability_debt.txt, each of which the leaf
verifier passes only while it breaks exactly its listed rules.  A function no movie executes has only the leaf
verifier as evidence; it is named.
"""

import argparse
import concurrent.futures
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools"))

import hand_accept  # noqa: E402

BUILD = os.path.join(ROOT, "build")
ROM = os.path.join(ROOT, "rom", "ristar.md")
WORK = os.path.join(BUILD, "check-hand")
GAME_SET = os.path.join(BUILD, "gen", "deferred.txt")
HAND_HEADLESS = os.path.join(BUILD, "ristar-headless")
NOHAND_HEADLESS = os.path.join(BUILD, "nohand", "ristar-headless")
HAND_TRACE = os.path.join(BUILD, "ristar-trace")
NOHAND_TRACE = os.path.join(BUILD, "nohand", "ristar-trace")
TRACE_MOVIES = (("idle", 3000), ("level1", 3600))
JOBS = 4


class CheckError(Exception):
    pass


def fail(reason):
    print("FAIL: check-hand %s" % reason)
    return 1


def movie_frames(name):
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


def read_text(path):
    with open(path, "r", encoding="ascii") as handle:
        return handle.read()


def check_sets():
    game = read_text(GAME_SET)
    for path in (os.path.join(BUILD, "ristar-trace-defer.set"),
                 os.path.join(BUILD, "nohand", "deferred.txt")):
        if read_text(path) != game:
            raise CheckError("%s is not build/gen/deferred.txt; rebuild "
                             "without DEFER/NOHAND_DEFER"
                             % os.path.relpath(path, ROOT))
    return game.count("\n")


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


def compare_movie(movie):
    hand_out = os.path.join(WORK, "runs", movie, "hand")
    nohand_out = os.path.join(WORK, "runs", movie, "nohand")
    hand = run_game(HAND_HEADLESS, movie, hand_out)
    nohand = run_game(NOHAND_HEADLESS, movie, nohand_out)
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
    return movie, True, "frames=%d/%d equal in all six columns%s" % (
        frames, movie_frames(movie), trap)


def trace_compare_with(movie, frames, defer):
    result = subprocess.run(
        ["make", "--no-print-directory", "trace-compare", "MOVIE=" + movie,
         "FRAMES=%d" % frames, "TRACE_CYCLES=1", "DEFER=" + defer],
        cwd=ROOT, capture_output=True, text=True)
    lines = [line for line in (result.stdout + result.stderr).splitlines()
             if line.strip() and not line.startswith("make")]
    detail = [line for line in lines if line.startswith("trace:")]
    verdict = [line for line in lines if line.startswith(("PASS:", "FAIL:"))]
    last = verdict[-1] if verdict else (lines[-1] if lines else "")
    return result.returncode, last, detail


def trace_compare(movie, frames):
    return trace_compare_with(movie, frames, GAME_SET)


def count_run(binary, movie, points_file, tag):
    out = os.path.join(WORK, "counts", movie, tag)
    counts_path = out + ".counts"
    env = dict(os.environ, RISTAR_COUNT_PCS=points_file,
               RISTAR_COUNT_OUT=counts_path)
    code, last = run_game(binary, movie, out, env)
    counts = {}
    if os.path.exists(counts_path):
        for line in read_text(counts_path).splitlines():
            pc, records, interrupts, unwinds = line.split()
            counts[int(pc, 16)] = (int(records), int(interrupts), int(unwinds))
    return movie, tag, code, last, counts


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--movies", help="space-separated subset of movies/")
    args = parser.parse_args(argv)
    movies = args.movies.split() if args.movies else all_movies()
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
    for address in sorted(lines):
        try:
            print(hand_accept.run_verify_leaf(
                address, hand_accept.function_dir(address), "check-hand"))
        except hand_accept.AcceptError as error:
            return fail(str(error).splitlines()[0])

    try:
        deferred = check_sets()
    except (OSError, CheckError) as error:
        return fail(str(error))
    print("deferral set: build/gen/deferred.txt, %d addresses, used by "
          "ristar-trace-defer and the no-hand build" % deferred)

    with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
        results = list(pool.map(compare_movie, movies))
    for movie, ok, detail in results:
        print("hand vs no-hand %s: %s" % (movie, detail))
    bad = [movie for movie, ok, _ in results if not ok]
    if bad:
        return fail("hand build differs from the no-hand build on %s"
                    % " ".join(bad))

    for movie, frames in TRACE_MOVIES:
        code, last, detail = trace_compare(movie, frames)
        for line in detail:
            print("trace %s: %s" % (movie, line))
        print("trace %s %d frames DEFER=build/gen/deferred.txt: %s"
              % (movie, frames, last))
        if code != 0 or not last.startswith("PASS: trace-compare"):
            return fail("trace-compare %s against the rig: %s" % (movie, last))

    if deferred:
        empty = os.path.join(WORK, "empty-set.txt")
        open(empty, "w").close()
        verdict = None
        for movie, frames in (("idle", 600),) + TRACE_MOVIES[1:]:
            code, last, _ = trace_compare_with(movie, frames, empty)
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
    with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
        runs = list(pool.map(lambda job: count_run(job[0], job[1], points_file,
                                                   job[2]), jobs))
    by_run = {(movie, tag): counts for movie, tag, _, _, counts in runs}
    exits = {(movie, tag): (code, last) for movie, tag, code, last, _ in runs}
    for movie, tag, code, last, counts in runs:
        if code != 0:
            print("trace build %s %s exit=%d %s" % (tag, movie, code, last))
    for movie in movies:
        if exits[(movie, "hand")] != exits[(movie, "nohand")]:
            return fail("the hand and the no-hand trace build end differently "
                        "on %s: %r vs %r" % (movie, exits[(movie, "hand")],
                                             exits[(movie, "nohand")]))
        if by_run[(movie, "hand")] != by_run[(movie, "nohand")]:
            return fail("sync-point counts differ between the hand and the "
                        "no-hand trace build on %s" % movie)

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
    print("PASS: check-hand functions=%d executed=%d never_executed=%d "
          "readability_debt=%d" % (len(lines), len(executed), len(never),
                                   len(debt)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
