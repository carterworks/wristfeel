#!/usr/bin/env python3
"""Pick the generated C files the level runner links.

The translator splits functions over gen_NNN.c files and moves them between
files from one translation to the next, so the make file cannot name the files.
This script reads the runner, finds every fn_XXXXXX it calls, follows the calls
of the translated bodies, and prints the files that define them.

On this tree the exact translation in build/gen has plain fn_XXXXXX bodies and
no orig_ or hand_ wrapper.  The decompiled translation in build/gen-decomp
(after ./dev decomp) has orig_XXXXXX plus a one-line fn_XXXXXX shim that
tail-calls hand_XXXXXX; when a generated tree has them, the stub file maps each
hand_XXXXXX back to orig_XXXXXX so the runner exercises the translation."""
import argparse
import glob
import os
import re
import sys

DEFINITION_RE = re.compile(
    r"^void (fn|orig)_([0-9A-F]{6})\(struct cpu \*c\)", re.M)
CALL_RE = re.compile(r"\b(fn|orig|hand)_([0-9A-F]{6})\(")


def fail(message):
    print("FAIL: check-assets-levels %s" % message)
    sys.exit(1)


def index_definitions(gen_dir):
    """symbol -> (file, body) for every fn_/orig_ definition in gen_*.c."""
    definitions = {}
    paths = sorted(glob.glob(os.path.join(gen_dir, "gen_[0-9]*.c")))
    if not paths:
        fail("no gen_*.c files in %s; run ./dev translate" % gen_dir)
    for path in paths:
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
        starts = list(DEFINITION_RE.finditer(text))
        for number, match in enumerate(starts):
            end = (starts[number + 1].start() if number + 1 < len(starts)
                   else len(text))
            symbol = "%s_%s" % (match.group(1), match.group(2))
            definitions[symbol] = (path, text[match.end():end])
    return definitions


def runner_roots(source):
    with open(source, "r", encoding="utf-8") as handle:
        text = handle.read()
    return sorted({"fn_" + address
                   for kind, address in CALL_RE.findall(text) if kind == "fn"})


def closure(roots, definitions, gen_dir):
    files, hand_stubs = set(), set()
    pending, seen = list(roots), set()
    while pending:
        symbol = pending.pop()
        if symbol in seen:
            continue
        seen.add(symbol)
        if symbol.startswith("hand_"):
            hand_stubs.add(symbol[len("hand_"):])
            pending.append("orig_" + symbol[len("hand_"):])
            continue
        if symbol not in definitions:
            fail("function %s not found in %s" % (symbol, gen_dir))
        path, body = definitions[symbol]
        files.add(path)
        pending.extend("%s_%s" % call for call in CALL_RE.findall(body))
    return sorted(files), sorted(hand_stubs)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--gen", required=True)
    parser.add_argument("--runner", required=True)
    parser.add_argument("--require", default="",
                        help="extra function addresses that must be found")
    parser.add_argument("--stubs", required=True,
                        help="C file written with the hand_ -> orig_ stubs")
    args = parser.parse_args()
    definitions = index_definitions(args.gen)
    roots = runner_roots(args.runner)
    roots += ["fn_" + address.upper() for address in args.require.split()]
    files, hand_stubs = closure(roots, definitions, args.gen)
    lines = ['#include "gen.h"', ""]
    for address in hand_stubs:
        lines.append("void hand_%s(struct cpu *c) { orig_%s(c); }"
                     % (address, address))
    text = "\n".join(lines) + "\n"
    try:
        with open(args.stubs, "r", encoding="utf-8") as handle:
            unchanged = handle.read() == text
    except FileNotFoundError:
        unchanged = False
    if not unchanged:
        with open(args.stubs, "w", encoding="utf-8") as handle:
            handle.write(text)
    print(" ".join(files))
    return 0


if __name__ == "__main__":
    sys.exit(main())
