#!/usr/bin/env python3
"""check-translate: unit tests, real translation, and a compile of every file."""

import concurrent.futures
import glob
import os
import re
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ROM = os.path.join(ROOT, "rom", "ristar.md")
# Its own tree: this translation has no RAM segment, and rewriting the shared
# build/gen with it made the next target re-translate and recompile the game.
GEN = os.environ.get("RISTAR_CHECK_GEN") or os.path.join(ROOT, "build", "check-translate", "gen")
OBJ = os.path.join(GEN, "obj")
REPORT = os.path.join(GEN, "translate_report.txt")
RUN_TESTS = os.path.join(ROOT, "tests", "translate", "run_tests.py")
MEMTIME = os.path.join(ROOT, "tests", "translate", "memtime.py")
CFLAGS = [
    "-O1", "-c", "-Wall",
    "-Wno-unused-label", "-Wno-unused-variable", "-Wno-unused-but-set-variable",
]


def fail(reason):
    print("FAIL: check-translate %s" % reason)
    return 1


def relay(result):
    if result.stdout:
        sys.stdout.write(result.stdout)
    if result.stderr:
        sys.stderr.write(result.stderr)


def run_unit_tests():
    result = subprocess.run([sys.executable, RUN_TESTS], cwd=ROOT,
                            capture_output=True, text=True)
    relay(result)
    return result.returncode == 0


def run_translation():
    started = time.monotonic()
    result = subprocess.run([
        sys.executable, os.path.join(ROOT, "tools", "translate.py"),
        "--rom", ROM, "--db", os.path.join(ROOT, "db"), "--out", GEN,
        "--replacements", os.path.join(ROOT, "src", "game", "replacements.txt"),
        "--quiet",
    ], cwd=ROOT, capture_output=True, text=True)
    elapsed = time.monotonic() - started
    if result.returncode != 0:
        relay(result)
        return None
    return elapsed


def compile_one(path):
    target = os.path.join(OBJ, os.path.basename(path) + ".o")
    command = [
        sys.executable, MEMTIME, "clang", *CFLAGS,
        "-I" + os.path.join(ROOT, "src", "platform"),
        "-I" + GEN,
        "-o", target, path,
    ]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    return path, target, result.returncode, result.stdout, result.stderr


WARNING = re.compile(r"warning: (.*?)(?:\s*\[(-W[^\]]+)\])?$")


def warning_kinds(stderr):
    kinds = {}
    for line in stderr.splitlines():
        match = WARNING.search(line.strip())
        if not match or "warning:" not in line:
            continue
        message, tag = match.group(1), match.group(2)
        kind = tag if tag else message[:60]
        kinds[kind] = kinds.get(kind, 0) + 1
    return kinds


def compile_all():
    sources = sorted(glob.glob(os.path.join(GEN, "*.c")))
    if not sources:
        return None, "no generated C files"
    os.makedirs(OBJ, exist_ok=True)
    for stale in glob.glob(os.path.join(OBJ, "*.o")):
        os.remove(stale)
    started = time.monotonic()
    kinds = {}
    peak = (0, None)
    errors = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        for path, target, code, stdout, stderr in pool.map(compile_one, sources):
            if stdout.strip():
                try:
                    rss = int(stdout.strip().splitlines()[-1])
                except ValueError:
                    rss = 0
                if rss > peak[0]:
                    peak = (rss, os.path.basename(path))
            for kind, count in warning_kinds(stderr).items():
                kinds[kind] = kinds.get(kind, 0) + count
            if code != 0:
                errors.append((path, stderr))
            elif not os.path.exists(target):
                errors.append((path, "object file missing"))
    elapsed = time.monotonic() - started
    if errors:
        path, stderr = errors[0]
        print("%s: %s" % (os.path.basename(path), stderr.strip()))
        return None, "%d of %d files failed to compile" % (len(errors), len(sources))
    return (elapsed, kinds, peak, len(sources)), None


def report_counts():
    counts = {}
    with open(REPORT, "r", encoding="utf-8") as handle:
        for line in handle:
            key, _, value = line.strip().partition(": ")
            if key in ("functions", "instructions", "untranslated instructions",
                       "tail calls", "calls through m68k_jump", "files"):
                counts[key] = int(value)
    return counts


def largest_file():
    best = (0, "")
    for path in glob.glob(os.path.join(GEN, "*.c")) + [os.path.join(GEN, "gen.h")]:
        try:
            with open(path, "r", encoding="utf-8") as handle:
                lines = sum(1 for _ in handle)
        except FileNotFoundError:
            continue
        if lines > best[0]:
            best = (lines, os.path.basename(path))
    return best


def main():
    if not os.path.exists(ROM):
        return fail("rom/ristar.md is missing")
    if not run_unit_tests():
        return fail("unit tests failed")
    generation = run_translation()
    if generation is None:
        return fail("translation failed")
    compiled, error = compile_all()
    if error is not None:
        return fail(error)
    elapsed, kinds, peak, file_count = compiled
    try:
        counts = report_counts()
    except (FileNotFoundError, ValueError):
        return fail("cannot read translate_report.txt")

    lines, name = largest_file()
    print("translation time: %.2f s" % generation)
    print("compile time: %.2f s (%d files)" % (elapsed, file_count))
    print("largest generated file: %s (%d lines)" % (name, lines))
    if peak[1] is not None:
        print("peak clang memory: %.1f MB (%s)" % (peak[0] / 1024.0, peak[1]))
    total = sum(kinds.values())
    print("warnings: %d" % total)
    for kind in sorted(kinds, key=lambda item: (-kinds[item], item)):
        print("  %s: %d" % (kind, kinds[kind]))
    print("PASS: check-translate functions=%d instructions=%d untranslated=%d" % (
        counts["functions"], counts["instructions"],
        counts["untranslated instructions"],
    ))
    return 0


if __name__ == "__main__":
    sys.exit(main())
