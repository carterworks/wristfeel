#!/usr/bin/env python3
"""check-verify-tree: the record-all tree matches build/gen and compiles.

Three checks:
  1. every translated body of build/gen is identical in build/verify/gen
     after normalising only the body's own function name;
  2. the whole record-all tree compiles at -O1 with 0 warnings, with the
     trivial record hooks from tests/verify;
  3. every function-table entry of the record-all tree points to a fn_
     wrapper: a record wrapper for an in-image function, the plain musttail
     wrapper to the hand-written symbol for an outside-image replacement.
"""

import argparse
import concurrent.futures
import glob
import os
import re
import subprocess
import sys
import time

DEFINITION = re.compile(r"^void ((?:orig|fn)_[0-9A-F]{6})\(struct cpu \*c\)(.*)$")
FUNCTAB = re.compile(
    r"\{\s*0x([0-9A-Fa-f]+)u?,\s*(fn_[0-9A-F]{6})\s*\},"
)
WARNING = re.compile(r"warning:")
CFLAGS = [
    "-O1", "-c", "-Wall",
    "-Wno-unused-label", "-Wno-unused-variable", "-Wno-unused-but-set-variable",
]


def fail(reason):
    print("FAIL: check-verify-tree %s" % reason)
    return 1


def parse_functions(path):
    definitions = {}
    with open(path, "r", encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    index = 0
    while index < len(lines):
        match = DEFINITION.match(lines[index])
        if match is None:
            index += 1
            continue
        name = match.group(1)
        rest = match.group(2).strip()
        if rest:
            definitions[name] = [rest]
            index += 1
            continue
        body = []
        index += 1
        while index < len(lines):
            body.append(lines[index])
            if lines[index] == "}":
                index += 1
                break
            index += 1
        definitions[name] = body
    return definitions


def bodies(directory):
    definitions = {}
    for path in sorted(glob.glob(os.path.join(directory, "gen_*.c"))):
        definitions.update(parse_functions(path))
    return definitions


def is_wrapper(body):
    return len(body) == 1 and "musttail" in body[0]


def address_of(name):
    return int(name.split("_", 1)[1], 16)


def compare_bodies(game, verify):
    game_bodies = {}
    for name, body in game.items():
        if is_wrapper(body):
            continue
        entry = address_of(name)
        if name.startswith("orig_"):
            game_bodies[entry] = (name, body)
        elif entry not in game_bodies:
            game_bodies[entry] = (name, body)
    mismatches = []
    for name in verify:
        if not name.startswith("orig_"):
            continue
        entry = address_of(name)
        if entry not in game_bodies:
            mismatches.append(
                "%06X: record-all body has no build/gen counterpart" % entry
            )
    for entry in sorted(game_bodies):
        name, body = game_bodies[entry]
        expected = verify.get("orig_%06X" % entry)
        if expected is None:
            mismatches.append("%06X: no orig_%06X body in the record-all tree"
                              % (entry, entry))
            continue
        if body != expected:
            difference = next(
                (index for index, (left, right) in enumerate(zip(body, expected))
                 if left != right),
                min(len(body), len(expected)),
            )
            left = body[difference] if difference < len(body) else "(end)"
            right = expected[difference] if difference < len(expected) else "(end)"
            mismatches.append(
                "%06X: body differs at line %d: %r != %r"
                % (entry, difference + 1, left, right)
            )
    return game_bodies, mismatches


def wrapper_lines(entry):
    return [
        "m68k_record_enter(0x%06Xu, c);" % entry,
        "orig_%06X(c);" % entry,
        "m68k_record_leave(0x%06Xu, c);" % entry,
    ]


def check_wrappers(verify, functab):
    problems = []
    entries = set()
    for entry, name in functab:
        entries.add(entry)
        body = verify.get(name)
        if body is None:
            problems.append("%06X: %s is not defined" % (entry, name))
            continue
        orig = "orig_%06X" % entry
        if orig in verify:
            text = "\n".join(line.strip() for line in body)
            for line in wrapper_lines(entry):
                if line not in text:
                    problems.append(
                        "%06X: %s does not call %s" % (entry, name, line)
                    )
                    break
        else:
            text = " ".join(body)
            if "__attribute__((musttail)) return " not in text:
                problems.append(
                    "%06X: outside-image %s is not a musttail wrapper"
                    % (entry, name)
                )
    for name in verify:
        if not name.startswith("orig_"):
            continue
        entry = address_of(name)
        if entry not in entries:
            problems.append(
                "%06X: %s has no function-table entry" % (entry, name)
            )
    return problems


def parse_functab(path):
    functab = []
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            match = FUNCTAB.search(line)
            if match is not None:
                functab.append((int(match.group(1), 16), match.group(2)))
    return functab


PLATFORM = os.path.join(
    os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))),
    "src", "platform",
)


def compile_one(source, target, include):
    command = [
        "clang", *CFLAGS, "-I" + include, "-I" + PLATFORM, "-o", target, source,
    ]
    result = subprocess.run(command, capture_output=True, text=True)
    return source, result.returncode, result.stdout, result.stderr


def compile_tree(directory, hooks):
    sources = sorted(glob.glob(os.path.join(directory, "gen_*.c")))
    if not sources:
        return None, None, "no generated C files in %s" % directory
    sources.append(hooks)
    objects = os.path.join(os.path.dirname(directory), "obj")
    os.makedirs(objects, exist_ok=True)
    for stale in glob.glob(os.path.join(objects, "*.o")):
        os.remove(stale)
    errors = []
    warnings = []
    started = time.monotonic()
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        futures = [
            pool.submit(
                compile_one, source,
                os.path.join(objects, os.path.basename(source) + ".o"),
                directory,
            )
            for source in sources
        ]
        for future in concurrent.futures.as_completed(futures):
            source, code, stdout, stderr = future.result()
            if stdout.strip():
                errors.append((source, stdout.strip()))
            for line in stderr.splitlines():
                if WARNING.search(line):
                    warnings.append("%s: %s" % (os.path.basename(source), line.strip()))
            if code != 0:
                errors.append((source, stderr.strip()))
    if errors:
        source, text = errors[0]
        return None, None, "%s:\n%s" % (os.path.basename(source), text)
    if warnings:
        return None, None, "warnings:\n%s" % "\n".join(warnings[:10])
    return len(sources), time.monotonic() - started, None


def main(argv=None):
    parser = argparse.ArgumentParser(prog="check_tree.py")
    parser.add_argument("--game", default="build/gen")
    parser.add_argument("--verify", default="build/verify/gen")
    parser.add_argument("--hooks", default="tests/verify/record_hooks.c")
    args = parser.parse_args(argv)

    if not os.path.isdir(args.game):
        return fail("no game tree at %s" % args.game)
    if not os.path.isdir(args.verify):
        return fail("no record-all tree at %s (run ./dev translate)" % args.verify)
    game = bodies(args.game)
    verify = bodies(args.verify)
    if not game:
        return fail("no functions in %s" % args.game)
    game_bodies, mismatches = compare_bodies(game, verify)
    if mismatches:
        print("\n".join(mismatches[:10]))
        return fail("%d of %d bodies differ" % (len(mismatches), len(game_bodies)))
    functab = parse_functab(os.path.join(args.verify, "gen_functab.c"))
    if not functab:
        return fail("no function-table entries in %s" % args.verify)
    problems = check_wrappers(verify, functab)
    if problems:
        print("\n".join(problems[:10]))
        return fail("%d function-table wrappers are wrong" % len(problems))
    compiled, elapsed, error = compile_tree(args.verify, args.hooks)
    if error is not None:
        return fail(error)
    print("compile time: %.1f s (%d files incl. hooks)" % (elapsed, compiled))
    print(
        "PASS: check-verify-tree functions=%d identical=%d"
        % (len(functab), len(game_bodies))
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
