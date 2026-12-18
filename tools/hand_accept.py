#!/usr/bin/env python3
"""Accept verified hand-written functions into the game and keep them honest.

    python3 tools/hand_accept.py accept 02B758 [--states N] [--seed S]
    python3 tools/hand_accept.py list
    python3 tools/hand_accept.py check-shipped
    python3 tools/hand_accept.py verify 02B758 [--states N] [--seed S]
    python3 tools/hand_accept.py sync-points
    python3 tools/hand_accept.py self-test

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

`list` prints the source of every in-image replacement for mk/game.mk;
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
READABILITY_DEBT = os.path.join(HAND_DIR, "readability_debt.txt")
# Review 0006 C2: these four were shipped before the readability rules
# existed. The list may only shrink; hand-accept never adds to it.
READABILITY_DEBT_ALLOWED = frozenset({0x004E5E, 0x05844A, 0x0C9D4E, 0x0C9D78})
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


NAMES_HEADER = os.path.join(ROOT, "build", "gen", "names.h")
NAMES_DEFINE_RE = re.compile(r"#define\s+([A-Za-z_]\w*)(.*)")
NAMES_HELPER_RE = re.compile(r"static\s+inline\s+[^(]*?\b([A-Za-z_]\w*)\s*\(")


def names_header_entries(text):
    """Each names.h identifier with the text that gives it its meaning."""
    entries = {}
    lines = text.split("\n")
    index = 0
    while index < len(lines):
        line = lines[index]
        define = NAMES_DEFINE_RE.match(line)
        helper = NAMES_HELPER_RE.match(line)
        if define:
            entries[define.group(1)] = ("macro", "".join(
                define.group(2).split()))
        elif helper:
            end = index
            while end < len(lines) and lines[end] != "}":
                end += 1
            body = "\n".join(lines[index:end + 1])
            entries[helper.group(1)] = ("helper", body)
            index = end
        index += 1
    entries.pop("RISTAR_NAMES_H", None)
    return entries


def names_used(source, header_text):
    """The names.h identifiers a source depends on, each with its value.

    A source depends on every names.h identifier it spells (a local name that
    names.h later defines as a macro changes the source too) and on every one
    those spell in turn.  Only these are recorded, so adding unrelated names
    to the database leaves an accepted function's identity unchanged."""
    entries = names_header_entries(header_text)
    pending = set(IDENTIFIER_RE.findall(strip_comments(source))) & set(entries)
    used = {}
    while pending:
        name = pending.pop()
        if name in used:
            continue
        kind, text = entries[name]
        if kind == "macro":
            used[name] = text or "(empty)"
        else:
            used[name] = "inline:" + hashlib.sha256(
                " ".join(text.split()).encode()).hexdigest()[:12]
        pending |= (set(IDENTIFIER_RE.findall(text)) & set(entries)) - set(used)
    return dict(sorted(used.items()))


def format_names_used(used):
    return " ".join("%s=%s" % item for item in used.items()) or "(none)"


def parse_names_used(text):
    if text.strip() == "(none)":
        return {}
    return dict(item.split("=", 1) for item in text.split())


def names_changes(recorded, current):
    problems = []
    for name in sorted(set(recorded) | set(current)):
        old = recorded.get(name, "(unused)")
        new = current.get(name, "(missing)")
        if old != new:
            problems.append("names changed: %s old=%s new=%s"
                            % (name, old, new))
    return problems


def names_identity(directory, address, header=NAMES_HEADER):
    """The used names of a shipped source against a names.h, and the
    differences from what its accepted.txt recorded."""
    with open(os.path.join(directory, source_name(address)), "r",
              encoding="utf-8") as handle:
        source = handle.read()
    with open(header, "r", encoding="utf-8") as handle:
        current = names_used(source, handle.read())
    record = read_names_record(directory)
    if record is None:
        return current, ["%s has no names_used line (accepted before the "
                         "names identity; re-accept it)" % RECORD]
    return current, names_changes(record, current)


def names_check(lines, header=NAMES_HEADER):
    problems = []
    for address in sorted(lines):
        _current, changes = names_identity(function_dir(address), address,
                                           header)
        problems.extend("%06X: %s" % (address, change) for change in changes)
    return problems


LIVE_MARK = " mode=live "


def live_requested(flag):
    return bool(flag) or os.environ.get("LIVE", "") not in ("", "0")


def verify_line_live(line):
    return LIVE_MARK in line + " "


def run_verify_leaf(address, directory, label, states=None, seed=None,
                    seed_index=1, live=False):
    command = [sys.executable, VERIFY_LEAF, "verify", "--fn", "%06X" % address,
               "--candidate", directory, "--label", label]
    if live:
        command.append("--live")
    if states:
        command += ["--states", str(states)]
    if seed is not None:
        command += ["--seed", str(seed)]
    env = dict(os.environ, VERIFY_SEED_INDEX=str(seed_index))
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True,
                            env=env)
    output = (result.stdout + result.stderr).strip().splitlines()
    last = output[-1] if output else ""
    if result.returncode != 0 or not last.startswith(
            "PASS: verify-leaf FN=%06X " % address):
        detail = "\n".join(output[-12:])
        raise AcceptError("verify-leaf FN=%06X on %s did not pass (exit %d):\n%s"
                          % (address, relative(directory), result.returncode,
                             detail))
    if verify_line_live(last) != live:
        raise AcceptError("verify-leaf FN=%06X passed in %s mode but "
                          "hand-accept was %s: %s"
                          % (address, "live" if verify_line_live(last)
                             else "exact", "given LIVE=1" if live
                             else "not given LIVE=1", last))
    return last


def run_verify_leaf_names(address, directory, label, states=None, seed=None,
                          seed_index=1, live=False):
    """run_verify_leaf, plus the names and staged bytes the verifier saw."""
    before = {name: sha256(os.path.join(directory, name))
              for name in shipped_names(directory, address)}
    command_last = run_verify_leaf(address, directory, label, states, seed,
                                   seed_index, live)
    after = {name: sha256(os.path.join(directory, name))
             for name in shipped_names(directory, address)}
    if before != after:
        raise AcceptError("staged files changed while verify-leaf ran: %s"
                          % relative(directory))
    result = os.path.join(ROOT, "build", "work", "verify_leaf",
                          "%06X" % address, label, "result.txt")
    identity = {}
    with open(result, "r", encoding="utf-8") as handle:
        for text in handle:
            key, _, value = text.rstrip("\n").partition("=")
            if key in ("names_sha256", "names_used", "source_sha256"):
                identity[key] = value
    if set(identity) != {"names_sha256", "names_used", "source_sha256"} or \
            text.rstrip("\n") != command_last:
        raise AcceptError("%s does not hold this run's names identity"
                          % relative(result))
    source = source_name(address)
    if after.get(source) != identity["source_sha256"]:
        raise AcceptError("staged %s does not match source_sha256 from the "
                          "verify run" % source)
    identity["file_hashes"] = after
    return command_last, identity


def stage(address, candidate=None):
    candidate = candidate or os.path.join(CANDIDATES, "fn_%06X" % address)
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


def write_record(directory, address, hashes, verify_line, identity,
                 second_line=None):
    lines = ["%s %s" % (name, hashes[name]) for name in sorted(hashes)]
    lines.append("names_sha256 %s" % identity["names_sha256"])
    lines.append("names_used %s" % identity["names_used"])
    if second_line is not None:
        lines.append("verify-leaf-second-seed %s" % second_line)
    if verify_line_live(verify_line):
        lines.append("mode live (registers and flags compared at the return "
                     "only where tools/liveness.py finds them live)")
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
            if text.startswith(NAMES_RECORD_KEYS):
                continue
            name, _, digest = text.partition(" ")
            hashes[name] = digest
    if verify_line is None:
        raise AcceptError("%s has no verify-leaf line" % relative(path))
    return hashes, verify_line


NAMES_RECORD_KEYS = ("names_sha256 ", "names_used ",
                     "verify-leaf-second-seed ", "mode ")


def read_names_record(directory):
    with open(os.path.join(directory, RECORD), "r", encoding="utf-8") as handle:
        for text in handle:
            if text.startswith("names_used "):
                return parse_names_used(text[len("names_used "):].strip())
    return None


def read_readability_debt():
    """XXXXXX R3,R5 lines: shipped functions allowed to break exactly these
    readability error rules until a decompile task rewrites them."""
    debt = {}
    if not os.path.isfile(READABILITY_DEBT):
        return debt
    with open(READABILITY_DEBT, "r", encoding="utf-8") as handle:
        for number, text in enumerate(handle, 1):
            text = text.split("#", 1)[0].strip()
            if not text:
                continue
            fields = text.split()
            rules = fields[1].split(",") if len(fields) == 2 else []
            if (len(fields) != 2 or not all(
                    re.fullmatch(r"R(1|2|3|4|5|6|10)", rule)
                    for rule in rules)):
                raise AcceptError("%s:%d: expected XXXXXX R<n>,R<n>"
                                  % (relative(READABILITY_DEBT), number))
            address = parse_address(fields[0])
            if address not in READABILITY_DEBT_ALLOWED:
                raise AcceptError(
                    "%s:%d: %06X was not shipped before the readability "
                    "rules; only %s may be listed"
                    % (relative(READABILITY_DEBT), number, address,
                       " ".join("%06X" % item
                                for item in sorted(READABILITY_DEBT_ALLOWED))))
            if address in debt:
                raise AcceptError("%s:%d: %06X is listed twice"
                                  % (relative(READABILITY_DEBT), number,
                                     address))
            debt[address] = tuple(rules)
    return debt


def update_replacements(address, sync, path=None):
    path = path or REPLACEMENTS
    with open(path, "r", encoding="utf-8") as handle:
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
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


HIDDEN_SEED = "seed=(hidden seed)"


def require_hidden_seed(seed):
    if seed is not None:
        raise AcceptError("acceptance takes no visible seed (SEED=/"
                          "VERIFY_SEED=): a worker who knows the seed can "
                          "tune a candidate to it; set VERIFY_SEED_FILE")
    if not os.environ.get("VERIFY_SEED_FILE"):
        raise AcceptError("acceptance needs a hidden seed: set "
                          "VERIFY_SEED_FILE to a file outside the repository "
                          "holding a random 64-bit number")


def record_seed_problem(verify_line):
    if HIDDEN_SEED not in verify_line or re.search(r"\bseed=\d", verify_line):
        return ("its verify-leaf line was not run with a hidden seed "
                "(re-accept it with VERIFY_SEED_FILE set)")
    return None


def stage_and_lint(address, candidate=None):
    staged = stage(address, candidate)
    with open(os.path.join(staged, source_name(address)), "r",
              encoding="utf-8") as handle:
        problems = lint(handle.read(), address)
    if problems:
        raise AcceptError("lint: fn_%06X.c: %s"
                          % (address, "; ".join(problems)))
    meta = read_meta(os.path.join(staged, "meta.txt"))
    return staged, parse_sync(meta["sync"])


def install(address, staged, sync, verify_line, identity, second_line=None,
            hand_dir=None, replacements=None):
    """Copy the verified staged bytes into the game tree (or a scratch
    destination) and record them."""
    problem = record_seed_problem(verify_line)
    if problem is not None:
        raise AcceptError(problem)
    expected = identity.get("file_hashes")
    if not expected:
        raise AcceptError("the verify run recorded no staged file hashes")
    present = shipped_names(staged, address)
    if set(present) != set(expected):
        raise AcceptError("staged files %s do not match the verified files %s"
                          % (sorted(present), sorted(expected)))
    hashes = {name: sha256(os.path.join(staged, name)) for name in present}
    for name in sorted(hashes):
        if hashes[name] != expected[name]:
            raise AcceptError("staged %s changed after verification: sha256 "
                              "%s, verified %s"
                              % (name, hashes[name][:16],
                                 expected[name][:16]))
    source = source_name(address)
    if hashes.get(source) != identity.get("source_sha256"):
        raise AcceptError("staged %s does not match the verify run's "
                          "source_sha256" % source)
    target = os.path.join(hand_dir or HAND_DIR, "fn_%06X" % address)
    if os.path.isdir(target):
        shutil.rmtree(target)
    os.makedirs(target)
    for name in hashes:
        shutil.copyfile(os.path.join(staged, name), os.path.join(target, name))
        if sha256(os.path.join(target, name)) != hashes[name]:
            raise AcceptError("copy of %s changed its bytes" % name)
    write_record(target, address, hashes, verify_line, identity, second_line)
    update_replacements(address, sync, replacements)
    return target


LIVE_CONDITIONS = (
    ("trace-compare",
     "a LIVE=1 result leaves dead flags that differ from the translation, "
     "which check-hand's comparison with the rig reports until trace-compare "
     "applies live masks"),
    ("table-bound",
     "the decompiled build does not check every assumed liveness table bound at "
     "run time (gate G1: no LIVE install before the run-time table check)"),
)
LIVE_CONDITIONS_MET = {"trace-compare": False, "table-bound": False}


def unmet_live_conditions(conditions_met=None):
    met = LIVE_CONDITIONS_MET if conditions_met is None else conditions_met
    return [name for name, _reason in LIVE_CONDITIONS
            if not met.get(name, False)]


def live_refusal_text(conditions_met=None):
    unmet = unmet_live_conditions(conditions_met)
    if not unmet:
        return None
    reasons = dict(LIVE_CONDITIONS)
    return ("a LIVE=1 install is refused while %s; accept it into a scratch "
            "directory with hand-accept-batch DEST=<dir>"
            % "; ".join("%s: %s" % (name, reasons[name]) for name in unmet))


LIVE_REFUSAL = live_refusal_text()


def refuse_live_install(conditions_met=None):
    text = live_refusal_text(conditions_met)
    if text is not None:
        raise AcceptError(text)


def destination_inside_src(dest):
    if not dest:
        return True
    source_root = os.path.realpath(os.path.join(ROOT, "src"))
    resolved = os.path.realpath(os.path.abspath(dest))
    return resolved == source_root or resolved.startswith(source_root + os.sep)


def accept(address, states=None, seed=None, live=False):
    if live:
        refuse_live_install()
    require_hidden_seed(seed)
    staged, sync = stage_and_lint(address)
    states = ACCEPTANCE_STATES if states is None else states
    verify_line, identity = run_verify_leaf_names(address, staged, "accept",
                                                  states, seed, live=live)
    target = install(address, staged, sync, verify_line, identity)
    print(verify_line)
    print("accepted %06X hand_%06X %s sync=%s"
          % (address, address, relative(target), format_sync(sync)))
    print("PASS: hand-accept FN=%06X" % address)


MOVIE_COVERAGE = os.path.join(ROOT, "build", "movies", "coverage")
ACCEPTANCE_STATES = 200000
BATCH_JOBS = 3


def movies_executing(address):
    """The recorded movies whose coverage (build/movies/coverage/<movie>/
    coverage.bin, one byte per ROM address as tools/worklist.py reads it)
    shows the entry executed."""
    movies = []
    try:
        names = sorted(os.listdir(MOVIE_COVERAGE))
    except OSError:
        return None
    for name in names:
        path = os.path.join(MOVIE_COVERAGE, name, "coverage.bin")
        try:
            with open(path, "rb") as handle:
                handle.seek(address)
                byte = handle.read(1)
        except OSError:
            continue
        if byte and byte[0]:
            movies.append(name)
    return movies


def batch_items(list_path, fns):
    """(address, candidate directory) for each address or directory."""
    words = []
    if list_path:
        with open(list_path, "r", encoding="utf-8") as handle:
            for text in handle:
                words.extend(text.split("#", 1)[0].split())
    words.extend((fns or "").split())
    items = []
    for word in words:
        if os.path.isdir(os.path.join(ROOT, word)) or os.path.isdir(word):
            directory = os.path.abspath(os.path.join(ROOT, word)
                                        if not os.path.isabs(word) else word)
            match = re.fullmatch(r"fn_([0-9A-Fa-f]{6})",
                                 os.path.basename(directory.rstrip("/")))
            if not match:
                raise AcceptError("%s is not a fn_XXXXXX directory" % word)
            items.append((int(match.group(1), 16), directory))
        else:
            address = parse_address(word)
            items.append((address, os.path.join(CANDIDATES,
                                                "fn_%06X" % address)))
    seen = set()
    for address, _directory in items:
        if address in seen:
            raise AcceptError("%06X is listed twice" % address)
        seen.add(address)
    if not items:
        raise AcceptError("no functions: give LIST=<file> or FNS=\"...\"")
    return items


def classify_failure(text):
    last = text.strip().splitlines()[-1] if text.strip() else ""
    if last.endswith(" readability") or "readability" in last.split()[-1:]:
        return "readability"
    if "lint:" in text or "lint " in last:
        return "lint"
    if "names database" in text or "names changed" in text or \
            "meta.txt name=" in text:
        return "names"
    return "verifier"


def function_shape(address):
    import verify_leaf
    record = verify_leaf.load_function(address)
    if record is None:
        return None, None
    info = verify_leaf.FunctionInfo(address, record, verify_leaf.read_rom())
    return len(info.addresses), info.branches + len(info.loops)


def batch_verify(address, candidate, states, stamp, shape, live=False):
    """Stage, lint and verify one function; never raises."""
    insns, branching = shape
    row = {"address": address, "insns": "-" if insns is None else insns,
           "seeds": 1}
    try:
        staged, sync = stage_and_lint(address, candidate)
        row["staged"], row["sync"] = staged, sync
        label = "batch-%s-s1" % stamp
        row["line"], row["identity"] = run_verify_leaf_names(
            address, staged, label, states, live=live)
        row["second"] = None
        if branching:
            row["seeds"] = 2
            row["second"], _identity = run_verify_leaf_names(
                address, staged, "batch-%s-s2" % stamp, states,
                seed_index=2, live=live)
        row["ok"] = True
    except (AcceptError, OSError, ValueError) as error:
        row["ok"] = False
        row["reason"] = classify_failure(str(error))
        row["detail"] = str(error).strip().splitlines()[-1][:160] \
            if str(error).strip() else "-"
    return row


def self_test_live_refusal():
    if "trace-compare" not in LIVE_REFUSAL or "table-bound" not in LIVE_REFUSAL:
        raise AcceptError("LIVE_REFUSAL does not name both conditions: %s"
                          % LIVE_REFUSAL)
    only_trace = {"trace-compare": True, "table-bound": False}
    text = live_refusal_text(only_trace)
    if text is None or "table-bound" not in text:
        raise AcceptError("only trace-compare marked met: refusal does not "
                          "name table-bound: %r" % text)
    try:
        refuse_live_install(only_trace)
    except AcceptError as error:
        if "table-bound" not in str(error):
            raise AcceptError("only trace-compare marked met: refusal does "
                              "not name table-bound: %s" % error)
    else:
        raise AcceptError("only trace-compare marked met: LIVE install was "
                          "not refused")
    both = {"trace-compare": True, "table-bound": True}
    if live_refusal_text(both) is not None:
        raise AcceptError("both LIVE conditions met still refuses: %s"
                          % live_refusal_text(both))
    refuse_live_install(both)
    for dest in ("./src/game/hand", "src/../src/game/hand",
                 os.path.join(ROOT, "src", "game", "hand")):
        try:
            accept_batch(None, "", dest=dest, live=True)
        except AcceptError as error:
            text = str(error)
            if "trace-compare" not in text or "table-bound" not in text:
                raise AcceptError("LIVE batch with DEST=%s refused for the "
                                  "wrong reason: %s" % (dest, text))
        else:
            raise AcceptError("LIVE batch with DEST=%s was not refused" % dest)


def self_test_tampered_stage(scratch, fixture, meta):
    staged = os.path.join(scratch, "staged")
    os.makedirs(staged)
    shutil.copyfile(fixture, os.path.join(staged, "fn_02B758.c"))
    shutil.copyfile(meta, os.path.join(staged, "meta.txt"))
    verified = {name: sha256(os.path.join(staged, name))
                for name in ("fn_02B758.c", "meta.txt")}
    verify_line = ("PASS: verify-leaf FN=02B758 seed=(hidden seed) source="
                   + verified["fn_02B758.c"][:16])
    identity = {"names_sha256": "0" * 64, "names_used": "",
                "source_sha256": verified["fn_02B758.c"],
                "file_hashes": verified}
    with open(os.path.join(staged, "fn_02B758.c"), "a",
              encoding="utf-8") as handle:
        handle.write("\n/* second writer */\n")
    hand_dir = os.path.join(scratch, "hand")
    replacements = os.path.join(scratch, "replacements.txt")
    with open(replacements, "w", encoding="utf-8") as handle:
        handle.write("")
    try:
        install(0x02B758, staged, [], verify_line, identity,
                hand_dir=hand_dir, replacements=replacements)
    except AcceptError as error:
        if "changed after verification" not in str(error):
            raise AcceptError("tampered stage refused for the wrong reason: "
                              "%s" % error)
    else:
        raise AcceptError("tampered staged file was installed")
    if os.path.exists(os.path.join(hand_dir, "fn_02B758")):
        raise AcceptError("tampered staged file left an installed dir")


def self_test_changed_shipped_source(scratch, fixture, meta):
    shipped_hand = os.path.join(scratch, "shipped_hand")
    shipped_dir = os.path.join(shipped_hand, "fn_02B758")
    os.makedirs(shipped_dir)
    shutil.copyfile(fixture, os.path.join(shipped_dir, "fn_02B758.c"))
    shutil.copyfile(meta, os.path.join(shipped_dir, "meta.txt"))
    hashes = {name: sha256(os.path.join(shipped_dir, name))
              for name in ("fn_02B758.c", "meta.txt")}
    verify_line = ("PASS: verify-leaf FN=02B758 seed=(hidden seed) source="
                   + hashes["fn_02B758.c"][:16])
    write_record(shipped_dir, 0x02B758, hashes, verify_line,
                 {"names_sha256": "0" * 64, "names_used": ""})
    replacements = os.path.join(scratch, "shipped_replacements.txt")
    with open(replacements, "w", encoding="utf-8") as handle:
        handle.write("02B758 hand_02B758 sync=\n")
    saved = (HAND_DIR, REPLACEMENTS, READABILITY_DEBT)
    try:
        globals()["HAND_DIR"] = shipped_hand
        globals()["REPLACEMENTS"] = replacements
        globals()["READABILITY_DEBT"] = os.path.join(scratch, "no_debt")
        check_shipped(quiet=True)
        with open(os.path.join(shipped_dir, "fn_02B758.c"), "a",
                  encoding="utf-8") as handle:
            handle.write("\n/* changed after acceptance */\n")
        try:
            check_shipped(quiet=True)
        except AcceptError as error:
            if "source= digest" not in str(error):
                raise AcceptError("changed shipped source failed for the "
                                  "wrong reason: %s" % error)
        else:
            raise AcceptError("changed shipped source passed check-shipped")
    finally:
        globals()["HAND_DIR"], globals()["REPLACEMENTS"], \
            globals()["READABILITY_DEBT"] = saved


def self_test_acceptance_states(scratch):
    import contextlib
    import io
    capture = {}

    def fake_require_hidden_seed(seed):
        return None

    def fake_stage_and_lint(address, candidate=None):
        staged = os.path.join(scratch, "single-stage")
        os.makedirs(staged, exist_ok=True)
        return staged, []

    def fake_run_verify(address, staged, label, states=None, seed=None,
                        seed_index=1, live=False):
        capture["states"] = states
        return ("PASS: verify-leaf FN=%06X seed=(hidden seed) source=%s"
                % (address, "0" * 16)), {"names_sha256": "0" * 64,
                                         "names_used": ""}

    def fake_install(address, staged, sync, verify_line, identity,
                     second_line=None, hand_dir=None, replacements=None):
        return staged

    fakes = {"require_hidden_seed": fake_require_hidden_seed,
             "stage_and_lint": fake_stage_and_lint,
             "run_verify_leaf_names": fake_run_verify,
             "install": fake_install}
    saved = {name: globals()[name] for name in fakes}
    try:
        globals().update(fakes)
        with contextlib.redirect_stdout(io.StringIO()):
            accept(0x02B758)
        if capture.get("states") != ACCEPTANCE_STATES:
            raise AcceptError("single accept hands states=%r to verify-leaf, "
                              "expected %d" % (capture.get("states"),
                                               ACCEPTANCE_STATES))
        capture.clear()
        batch_candidate = os.path.join(scratch, "fn_02B758")
        os.makedirs(batch_candidate, exist_ok=True)
        with contextlib.redirect_stdout(io.StringIO()):
            accept_batch(None, batch_candidate, states=0,
                         dest=os.path.join(scratch, "batch-dest"))
        if capture.get("states") != ACCEPTANCE_STATES:
            raise AcceptError("batch accept with states 0 hands states=%r to "
                              "verify-leaf, expected %d"
                              % (capture.get("states"), ACCEPTANCE_STATES))
    finally:
        globals().update(saved)


def self_test():
    """The acceptance rules that need no verifier run, on scratch copies of
    the straight_line fixture under build/work."""
    import tempfile
    self_test_live_refusal()
    cases = 1
    os.makedirs(os.path.join(ROOT, "build", "work"), exist_ok=True)
    scratch = tempfile.mkdtemp(prefix="hand-accept-self-test-",
                               dir=os.path.join(ROOT, "build", "work"))
    fixture_dir = os.path.join(ROOT, "tests", "verify_leaf", "accepted",
                               "straight_line")
    fixture = os.path.join(fixture_dir, "fn_02B758.c")
    meta = os.path.join(fixture_dir, "meta.txt")
    try:
        self_test_tampered_stage(scratch, fixture, meta)
        cases += 1
        self_test_changed_shipped_source(scratch, fixture, meta)
        cases += 1
        self_test_acceptance_states(scratch)
        cases += 1
    finally:
        shutil.rmtree(scratch, ignore_errors=True)
    print("PASS: hand-accept self-test cases=%d" % cases)


def accept_batch(list_path, fns, states=None, seed=None, dest=None,
                 live=False):
    """Verify each listed candidate with the hidden seed (a second hidden
    seed when it branches), then accept every one that passes; a rejection
    is a row of the table, never the end of the batch."""
    import concurrent.futures
    import time
    if live and destination_inside_src(dest):
        refuse_live_install()
    require_hidden_seed(seed)
    items = batch_items(list_path, fns)
    states = states or ACCEPTANCE_STATES
    hand_dir = replacements = None
    if dest:
        hand_dir = os.path.abspath(dest)
        replacements = os.path.join(hand_dir, "replacements.txt")
        os.makedirs(hand_dir, exist_ok=True)
        if not os.path.isfile(replacements):
            shutil.copyfile(REPLACEMENTS, replacements)
    stamp = time.strftime("%Y%m%d-%H%M%S")
    started = time.monotonic()
    shapes = {}
    for address, _candidate in items:
        try:
            shapes[address] = function_shape(address)
        except Exception:
            shapes[address] = (None, True)
    with concurrent.futures.ThreadPoolExecutor(BATCH_JOBS) as pool:
        rows = list(pool.map(lambda item: batch_verify(
            item[0], item[1], states, stamp, shapes[item[0]], live), items))
    for row in rows:
        if not row["ok"]:
            continue
        try:
            install(row["address"], row["staged"], row["sync"], row["line"],
                    row["identity"], row["second"], hand_dir, replacements)
        except (AcceptError, OSError) as error:
            row["ok"] = False
            row["reason"] = "install"
            row["detail"] = str(error).splitlines()[0][:160]
    counts = {"accepted": 0, "verifier": 0, "readability": 0, "other": 0}
    print("%-6s %5s %-4s %-11s %s" % ("FN", "insns", "", "reason",
                                       "executed by movies / detail"))
    for row in rows:
        movies = movies_executing(row["address"])
        movie_text = ("(no coverage in build/movies/coverage)"
                      if movies is None else ",".join(movies) or "none")
        if row["ok"]:
            counts["accepted"] += 1
            print("%06X %5s PASS %-11s %s seeds=%d"
                  % (row["address"], row["insns"], "-", movie_text,
                     row["seeds"]))
        else:
            key = row["reason"] if row["reason"] in counts else "other"
            counts[key] += 1
            print("%06X %5s FAIL %-11s %s | %s"
                  % (row["address"], row["insns"], row["reason"], movie_text,
                     row["detail"]))
    print("destination: %s; states=%d per seed; %.0f s"
          % (relative(hand_dir) if hand_dir and hand_dir.startswith(ROOT)
             else hand_dir or relative(HAND_DIR), states,
             time.monotonic() - started))
    if counts["accepted"] and not dest:
        print("next: ./dev check-hand (once for the whole batch)")
    print("PASS: hand-accept-batch accepted=%d rejected_verifier=%d "
          "rejected_readability=%d rejected_other=%d"
          % (counts["accepted"], counts["verifier"], counts["readability"],
             counts["other"]))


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
            hashes, verify_line = read_record(directory)
        except (OSError, AcceptError) as error:
            problems.append("%06X: %s" % (address, error))
            continue
        seed_problem = record_seed_problem(verify_line)
        if seed_problem is not None:
            problems.append("%06X: %s" % (address, seed_problem))
        match = re.search(r"(?:^|\s)source=([0-9a-f]+)(?:\s|$)",
                          verify_line)
        source_path = os.path.join(directory, source_name(address))
        if match is None:
            problems.append("%06X: its verify-leaf line has no source= "
                            "digest" % address)
        elif sha256(source_path)[:len(match.group(1))] != match.group(1):
            problems.append("%06X: %s differs from the source= digest of its "
                            "recorded verify-leaf line (re-accept it with "
                            "./dev hand-accept FN=%06X)"
                            % (address, source_name(address), address))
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
    try:
        for address in sorted(read_readability_debt()):
            if address not in lines:
                problems.append("%06X is on %s but not shipped"
                                % (address, relative(READABILITY_DEBT)))
    except AcceptError as error:
        problems.append(str(error))
    if os.path.isdir(HAND_DIR):
        for name in sorted(os.listdir(HAND_DIR)):
            if name == os.path.basename(READABILITY_DEBT):
                continue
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


def verify_shipped(address, states=None, seed=None, header=NAMES_HEADER):
    lines = check_shipped(quiet=True)
    if address not in lines:
        raise AcceptError("%06X has no replacement line" % address)
    problems = names_check([address], header)
    if problems:
        raise AcceptError("; ".join(problems))
    _hashes, recorded = read_record(function_dir(address))
    print(run_verify_leaf(address, function_dir(address), "shipped", states,
                          seed, live=verify_line_live(recorded)))


def sync_points():
    points = set()
    for line in read_replacements().values():
        points.add(line.address)
        points.update(line.sync)
    for point in sorted(points):
        print("%06X" % point)


def main(argv):
    if len(argv) == 1 and argv[0] not in ("list", "check-shipped", "batch",
                                          "sync-points", "self-test",
                                          "-h", "--help"):
        argv = ["accept"] + argv
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("accept", "verify"):
        item = sub.add_parser(name)
        item.add_argument("fn")
        item.add_argument("--states", type=int)
        item.add_argument("--seed")
        item.add_argument("--live", action="store_true")
        if name == "verify":
            item.add_argument("--names-header", default=NAMES_HEADER)
    batch = sub.add_parser("batch")
    batch.add_argument("--list")
    batch.add_argument("--fns")
    batch.add_argument("--states", type=int)
    batch.add_argument("--seed")
    batch.add_argument("--dest")
    batch.add_argument("--live", action="store_true")
    sub.add_parser("list")
    sub.add_parser("check-shipped")
    sub.add_parser("sync-points")
    sub.add_parser("self-test")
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
        elif args.command == "self-test":
            self_test()
        elif args.command == "batch":
            accept_batch(args.list, args.fns, args.states, args.seed,
                         args.dest, live_requested(args.live))
        elif args.command == "verify":
            verify_shipped(parse_address(args.fn), args.states, args.seed,
                           args.names_header)
        else:
            accept(parse_address(args.fn), args.states, args.seed,
                   live_requested(args.live))
    except (AcceptError, OSError, ValueError) as error:
        print("FAIL: hand-%s %s" % ("accept-batch" if args.command == "batch"
                                    else args.command, error))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
