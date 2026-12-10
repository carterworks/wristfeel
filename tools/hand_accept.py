#!/usr/bin/env python3
"""Accept verified hand-written functions into the game and keep them honest.

    python3 tools/hand_accept.py accept 02B758 [--states N] [--seed S]
    python3 tools/hand_accept.py list
    python3 tools/hand_accept.py check-shipped
    python3 tools/hand_accept.py verify 02B758 [--states N] [--seed S]
    python3 tools/hand_accept.py shim --out FILE
    python3 tools/hand_accept.py sync-points

An accepted function lives in `src/game/hand/fn_XXXXXX/`: `fn_XXXXXX.c`,
`meta.txt`, optionally `states.txt`, and `accepted.txt`.  That directory is a
leaf-verifier candidate directory, so the shipped bytes are the bytes
`tools/verify_leaf.py verify --candidate` checks.  `accepted.txt` holds the
SHA-256 of each file and the verifier's PASS line; `check-shipped` (run by
every game build) fails when a shipped file differs from those hashes, when a
replacement line has no directory or a directory has no line, or when a source
breaks the preprocessor rules below (review 0005 finding P1).

`accept` copies the candidate from `candidates/fn_XXXXXX/` to a staging
directory, runs the preprocessor rules and the leaf verifier on the staged
files, then copies exactly those bytes into the game tree, writes
`accepted.txt` and adds or updates the line
`XXXXXX hand_XXXXXX sync=...` in `src/game/replacements.txt`.  Accepting an
already accepted function replaces it (a rewritten candidate is re-accepted
the same way).

`list` prints the source of every in-image replacement for mk/game.mk; `shim`
writes the no-hand build's `hand_XXXXXX` -> `orig_XXXXXX` tail calls;
`sync-points` prints every declared sync point (entries included) in the
deferral-file format for the trace build's per-address counters.
"""

import argparse
import hashlib
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPLACEMENTS = os.path.join(ROOT, "src", "game", "replacements.txt")
HAND_DIR = os.path.join(ROOT, "src", "game", "hand")
CANDIDATES = os.path.join(ROOT, "candidates")
STAGING = os.path.join(ROOT, "build", "hand", "accept")
VERIFY_LEAF = os.path.join(ROOT, "tools", "verify_leaf.py")

SHIPPED_FILES = ("meta.txt", "states.txt")
RECORD = "accepted.txt"
ALLOWED_INCLUDES = ('"m68k.h"', '"m68k_hand.h"', '"names.h"')
C_KEYWORDS = frozenset("""
    auto break case char const continue default do double else enum extern
    float for goto if inline int long register restrict return short signed
    sizeof static struct switch typedef union unsigned void volatile while
    _Alignas _Alignof _Atomic _Bool _Complex _Generic _Imaginary _Noreturn
    _Static_assert _Thread_local asm
""".split())
RESERVED_MACROS = frozenset({"SYNC", "CHARGE", "INSN", "M68K_TRACE",
                             "M68K_DEFER", "M68K_BUS_EXTERN"})
IDENTIFIER_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
DEFINE_RE = re.compile(r"#\s*define\s+([A-Za-z_][A-Za-z0-9_]*)(\(|\s|$)")
INCLUDE_RE = re.compile(r"#\s*include\s+(\S+)\s*$")


class AcceptError(Exception):
    pass


def parse_address(text):
    text = text.strip()
    if text.upper().startswith("FN="):
        text = text[3:]
    if not re.fullmatch(r"[0-9A-Fa-f]{1,6}", text):
        raise AcceptError("invalid function address %r" % text)
    return int(text, 16)


def function_dir(address):
    return os.path.join(HAND_DIR, "fn_%06X" % address)


def source_name(address):
    return "fn_%06X.c" % address


def relative(path):
    return os.path.relpath(path, ROOT)


class Line:
    __slots__ = ("address", "symbol", "sync", "number")


def read_replacements():
    """In-image replacement lines (the three-field form), by address."""
    lines = {}
    with open(REPLACEMENTS, "r", encoding="utf-8") as handle:
        for number, text in enumerate(handle, 1):
            fields = text.split()
            if not fields or fields[0].startswith("#"):
                continue
            if len(fields) == 2:
                continue
            if len(fields) != 3 or not fields[2].startswith("sync="):
                raise AcceptError("%s:%d: expected ADDRESS SYMBOL sync=..."
                                  % (relative(REPLACEMENTS), number))
            line = Line()
            line.number = number
            line.address = parse_address(fields[0])
            line.symbol = fields[1]
            line.sync = parse_sync(fields[2][len("sync="):])
            if line.symbol != "hand_%06X" % line.address:
                raise AcceptError(
                    "%s:%d: an accepted function's symbol is hand_%06X, "
                    "not %s" % (relative(REPLACEMENTS), number, line.address,
                                line.symbol))
            if line.address in lines:
                raise AcceptError("%s:%d: %06X is listed twice"
                                  % (relative(REPLACEMENTS), number,
                                     line.address))
            lines[line.address] = line
    return lines


def parse_sync(text):
    points = []
    for item in filter(None, text.split(",")):
        points.append(parse_address(item))
    if len(set(points)) != len(points):
        raise AcceptError("duplicate sync address in %r" % text)
    return tuple(sorted(points))


def format_sync(points):
    return ",".join("%06X" % point for point in points)


def read_meta(path):
    meta = {}
    with open(path, "r", encoding="utf-8") as handle:
        for text in handle:
            text = text.strip()
            if not text or text.startswith("#") or "=" not in text:
                continue
            key, value = text.split("=", 1)
            meta[key.strip()] = value.strip()
    if "sync" not in meta:
        raise AcceptError("%s has no sync= line" % relative(path))
    return meta


def sha256(path):
    with open(path, "rb") as handle:
        return hashlib.sha256(handle.read()).hexdigest()


def strip_comments(source):
    """The source with comments replaced by spaces; newlines are kept."""
    out = []
    index = 0
    length = len(source)
    while index < length:
        if source.startswith("/*", index):
            end = source.find("*/", index + 2)
            if end < 0:
                raise AcceptError("unterminated comment")
            out.append(re.sub(r"[^\n]", " ", source[index:end + 2]))
            index = end + 2
        elif source.startswith("//", index):
            end = source.find("\n", index)
            end = length if end < 0 else end
            out.append(" " * (end - index))
            index = end
        elif source[index] in "\"'":
            quote = source[index]
            end = index + 1
            while end < length and source[end] != quote:
                end += 2 if source[end] == "\\" else 1
            out.append(source[index:end + 1])
            index = end + 1
        else:
            out.append(source[index])
            index += 1
    return "".join(out)


def lint(source, address):
    """Review 0005 P1: what is verified must be what ships, whatever is defined.

    The leaf verifier compiles with -DM68K_TRACE and the shipped game without
    it, so a source may hold no conditional compilation and no way to detect
    its build; with that, the platform headers are the only difference between
    the two compilations.
    """
    problems = []
    if "\\\n" in source:
        problems.append("a backslash line continuation")
    if "??" in source or "%:" in source:
        problems.append("a trigraph or the %: digraph")
    text = strip_comments(source)
    for number, line in enumerate(text.split("\n"), 1):
        stripped = line.strip()
        if stripped.startswith("#"):
            include = INCLUDE_RE.fullmatch(stripped)
            define = DEFINE_RE.match(stripped)
            if include:
                if include.group(1) not in ALLOWED_INCLUDES:
                    problems.append("line %d includes %s" % (number,
                                                             include.group(1)))
            elif define:
                name = define.group(1)
                if (name in C_KEYWORDS or name in RESERVED_MACROS
                        or name.startswith("_") or name.startswith("M68K_")
                        or name.startswith("m68k_")):
                    problems.append("line %d defines the reserved name %s"
                                    % (number, name))
            else:
                problems.append("line %d has the directive %r"
                                % (number, stripped.split()[0] if
                                   stripped.split() else "#"))
            continue
        if '"' in line:
            problems.append("line %d has a string literal" % number)
        for name in IDENTIFIER_RE.findall(re.sub(r"'(\\.|[^'])*'", " ", line)):
            if name == "__attribute__":
                continue
            if name.startswith("__") or name in ("asm", "extern", "_Pragma"):
                problems.append("line %d uses %s" % (number, name))
    for match in re.finditer(r"__attribute__\s*\(\((.*?)\)\)", text):
        if match.group(1).strip() != "musttail":
            problems.append("__attribute__((%s))" % match.group(1).strip())
    if not re.search(r"\bvoid\s+hand_%06X\s*\(\s*struct\s+cpu\s*\*\s*c\s*\)"
                     % address, text):
        problems.append("no void hand_%06X(struct cpu *c)" % address)
    return problems


def run_verify_leaf(address, directory, label, states=None, seed=None):
    command = [sys.executable, VERIFY_LEAF, "verify", "--fn", "%06X" % address,
               "--candidate", directory, "--label", label]
    if states:
        command += ["--states", str(states)]
    if seed is not None:
        command += ["--seed", str(seed)]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    output = (result.stdout + result.stderr).strip().splitlines()
    last = output[-1] if output else ""
    if result.returncode != 0 or not last.startswith(
            "PASS: verify-leaf FN=%06X " % address):
        detail = "\n".join(output[-12:])
        raise AcceptError("verify-leaf FN=%06X on %s did not pass (exit %d):\n%s"
                          % (address, relative(directory), result.returncode,
                             detail))
    return last


def stage(address):
    candidate = os.path.join(CANDIDATES, "fn_%06X" % address)
    source = os.path.join(candidate, source_name(address))
    if not os.path.isfile(source):
        raise AcceptError("no candidate %s" % relative(source))
    directory = os.path.join(STAGING, "fn_%06X" % address)
    if os.path.isdir(directory):
        shutil.rmtree(directory)
    os.makedirs(directory)
    for name in (source_name(address),) + SHIPPED_FILES:
        path = os.path.join(candidate, name)
        if os.path.isfile(path):
            shutil.copyfile(path, os.path.join(directory, name))
    if not os.path.isfile(os.path.join(directory, "meta.txt")):
        raise AcceptError("%s has no meta.txt" % relative(candidate))
    return directory


def shipped_names(directory, address):
    return [name for name in (source_name(address),) + SHIPPED_FILES
            if os.path.isfile(os.path.join(directory, name))]


def write_record(directory, address, hashes, verify_line):
    lines = ["%s %s" % (name, hashes[name]) for name in sorted(hashes)]
    lines.append("verify-leaf %s" % verify_line)
    with open(os.path.join(directory, RECORD), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


def read_record(directory):
    path = os.path.join(directory, RECORD)
    hashes = {}
    verify_line = None
    with open(path, "r", encoding="utf-8") as handle:
        for text in handle:
            text = text.rstrip("\n")
            if text.startswith("verify-leaf "):
                verify_line = text[len("verify-leaf "):]
                continue
            name, _, digest = text.partition(" ")
            hashes[name] = digest
    if verify_line is None:
        raise AcceptError("%s has no verify-leaf line" % relative(path))
    return hashes, verify_line


def update_replacements(address, sync):
    with open(REPLACEMENTS, "r", encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    wanted = "%06X hand_%06X sync=%s" % (address, address, format_sync(sync))
    for index, text in enumerate(lines):
        fields = text.split()
        if fields and not fields[0].startswith("#") and \
                parse_address(fields[0]) == address:
            lines[index] = wanted
            break
    else:
        lines.append(wanted)
    with open(REPLACEMENTS, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


def accept(address, states=None, seed=None):
    staged = stage(address)
    with open(os.path.join(staged, source_name(address)), "r",
              encoding="utf-8") as handle:
        problems = lint(handle.read(), address)
    if problems:
        raise AcceptError("fn_%06X.c: %s" % (address, "; ".join(problems)))
    meta = read_meta(os.path.join(staged, "meta.txt"))
    sync = parse_sync(meta["sync"])
    verify_line = run_verify_leaf(address, staged, "accept", states, seed)
    hashes = {name: sha256(os.path.join(staged, name))
              for name in shipped_names(staged, address)}
    target = function_dir(address)
    if os.path.isdir(target):
        shutil.rmtree(target)
    os.makedirs(target)
    for name in hashes:
        shutil.copyfile(os.path.join(staged, name), os.path.join(target, name))
        if sha256(os.path.join(target, name)) != hashes[name]:
            raise AcceptError("copy of %s changed its bytes" % name)
    write_record(target, address, hashes, verify_line)
    update_replacements(address, sync)
    print(verify_line)
    print("accepted %06X hand_%06X %s sync=%s"
          % (address, address, relative(target), format_sync(sync)))
    print("PASS: hand-accept FN=%06X" % address)


def check_shipped(quiet=False):
    lines = read_replacements()
    problems = []
    for address in sorted(lines):
        line = lines[address]
        directory = function_dir(address)
        if not os.path.isdir(directory):
            problems.append("%06X: no %s" % (address, relative(directory)))
            continue
        try:
            hashes, _ = read_record(directory)
        except (OSError, AcceptError) as error:
            problems.append("%06X: %s" % (address, error))
            continue
        present = set(os.listdir(directory)) - {RECORD}
        if present != set(hashes):
            problems.append("%06X: files %s, accepted %s"
                            % (address, sorted(present), sorted(hashes)))
            continue
        for name in sorted(hashes):
            if sha256(os.path.join(directory, name)) != hashes[name]:
                problems.append("%06X: %s differs from the verified bytes "
                                "(re-accept it with ./dev hand-accept FN=%06X)"
                                % (address, name, address))
        meta = read_meta(os.path.join(directory, "meta.txt"))
        if parse_sync(meta["sync"]) != line.sync:
            problems.append("%06X: meta.txt sync=%s but %s says sync=%s"
                            % (address, meta["sync"], relative(REPLACEMENTS),
                               format_sync(line.sync)))
        with open(os.path.join(directory, source_name(address)), "r",
                  encoding="utf-8") as handle:
            for problem in lint(handle.read(), address):
                problems.append("%06X: %s" % (address, problem))
    if os.path.isdir(HAND_DIR):
        for name in sorted(os.listdir(HAND_DIR)):
            match = re.fullmatch(r"fn_([0-9A-F]{6})", name)
            if not match or int(match.group(1), 16) not in lines:
                problems.append("%s has no replacement line"
                                % relative(os.path.join(HAND_DIR, name)))
    if problems:
        raise AcceptError("shipped hand-written files:\n  "
                          + "\n  ".join(problems))
    if not quiet:
        print("PASS: hand-shipped functions=%d" % len(lines))
    return lines


def verify_shipped(address, states=None, seed=None):
    lines = check_shipped(quiet=True)
    if address not in lines:
        raise AcceptError("%06X has no replacement line" % address)
    print(run_verify_leaf(address, function_dir(address), "shipped", states,
                          seed))


def write_shim(out):
    lines = read_replacements()
    text = ['#include "gen.h"', ""]
    for address in sorted(lines):
        text.append("void hand_%06X(struct cpu *c) "
                    "{ __attribute__((musttail)) return orig_%06X(c); }"
                    % (address, address))
    body = "\n".join(text) + "\n"
    try:
        with open(out, "r", encoding="utf-8") as handle:
            if handle.read() == body:
                return
    except FileNotFoundError:
        pass
    with open(out, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(body)


def sync_points():
    points = set()
    for line in read_replacements().values():
        points.add(line.address)
        points.update(line.sync)
    for point in sorted(points):
        print("%06X" % point)


def main(argv):
    if len(argv) == 1 and argv[0] not in ("list", "check-shipped",
                                          "sync-points", "-h", "--help"):
        argv = ["accept"] + argv
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("accept", "verify"):
        item = sub.add_parser(name)
        item.add_argument("fn")
        item.add_argument("--states", type=int)
        item.add_argument("--seed")
    sub.add_parser("list")
    sub.add_parser("check-shipped")
    sub.add_parser("sync-points")
    shim = sub.add_parser("shim")
    shim.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    try:
        if args.command == "list":
            for address in sorted(read_replacements()):
                print(relative(os.path.join(function_dir(address),
                                            source_name(address))))
        elif args.command == "check-shipped":
            check_shipped()
        elif args.command == "sync-points":
            sync_points()
        elif args.command == "shim":
            write_shim(args.out)
        elif args.command == "verify":
            verify_shipped(parse_address(args.fn), args.states, args.seed)
        else:
            accept(parse_address(args.fn), args.states, args.seed)
    except (AcceptError, OSError, ValueError) as error:
        print("FAIL: hand-%s %s" % (args.command, error))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
