#!/usr/bin/env python3
"""Report whether a heavy test process is actually executing.

Prints one line `quiet-machine busy=<n> kinds=<name:count,...>` and exits 0 when
nothing is busy or 1 otherwise. A process counts only when the program it is
executing is a leaf verifier, the play check, a suite or record run, `make test`,
or a landing; the match comes from the executable and the script or goal
arguments, never from a substring of the command line.
"""

import os
import re
import sys
from pathlib import Path

PYTHON = re.compile(r"^(?:python|pypy)(?:\d+(?:\.\d+)*)?$")
SHELLS = {"sh", "bash", "dash", "zsh", "ksh", "mksh", "ash", "busybox"}
SUITE_MODES = {
    "test", "suites-record", "landing-record", "soak",
    "translate", "translator", "translate-surface", "platform", "exact", "exact-smoke-menu",
    "exact-smoke-round1", "exact-smoke-round2-held", "exact-smoke-round2-held-late",
    "exact-smoke-round2-sound",
    "exact-other", "exact-hand", "play", "play-input", "play-timeline", "play-session", "play-audio",
    "decomp", "decomp-verifier", "decomp-hand", "repro", "web", "fast", "pictures",
}
MAKE_OPTIONS_WITH_ARG = {
    "-C", "-f", "-o", "-W", "-I", "-l",
    "--directory", "--file", "--makefile", "--old-file", "--assume-old",
    "--what-if", "--new-file", "--assume-new", "--include-dir", "--load-average",
    "--max-load",
}
TEST_SUITE_OPTIONS_WITH_ARG = {
    "--table", "--inputs", "--root", "--budget", "--times-dir", "--baseline", "--only",
}


def basename(path):
    return os.path.basename(path.rstrip("/")).lower()


def path_ends(path, suffix):
    normalized = path.replace("\\", "/")
    return normalized == suffix or normalized.endswith("/" + suffix)


def read_cmdline(pid):
    try:
        raw = Path(f"/proc/{pid}/cmdline").read_bytes()
    except OSError:
        return []
    return [part.decode("utf-8", "replace") for part in raw.split(b"\0") if part]


def read_exe(pid, fallback):
    try:
        return os.readlink(f"/proc/{pid}/exe")
    except OSError:
        return fallback


def python_script(args):
    if len(args) < 2:
        return None, None
    index = 1
    while index < len(args):
        token = args[index]
        if token == "--":
            index += 1
            break
        if token == "-":
            return None, None
        if token == "-c" or token.startswith("-c") or token == "-m" or token.startswith("-m"):
            return None, None
        if token in ("-W", "-X"):
            index += 2
            continue
        if token.startswith("-"):
            index += 1
            continue
        return token, index
    if index < len(args):
        return args[index], index
    return None, None


def shell_script(args):
    if len(args) < 2:
        return None, None
    index = 1
    while index < len(args):
        token = args[index]
        if token == "--":
            index += 1
            break
        if token == "-c" or (token.startswith("-") and not token.startswith("--") and "c" in token[1:]):
            return None, None
        if token in ("-o", "+o", "-O", "+O"):
            index += 2
            continue
        if token.startswith("-") and not token.startswith("--") and len(token) > 1:
            flags = token[1:]
            index += 2 if ("o" in flags or "O" in flags) else 1
            continue
        if token in ("--rcfile", "--init-file"):
            index += 2
            continue
        if token.startswith("--") or token.startswith("+"):
            index += 1
            continue
        return token, index
    if index < len(args):
        return args[index], index
    return None, None


def first_positional(args, with_value):
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--":
            return args[index + 1] if index + 1 < len(args) else None
        if token.startswith("--") and "=" in token:
            index += 1
            continue
        if token in with_value:
            index += 2
            continue
        if token.startswith("-"):
            index += 1
            continue
        return token
    return None


def make_has_test_goal(args):
    goals = []
    index = 1
    after_options = False
    while index < len(args):
        token = args[index]
        if after_options:
            goals.append(token)
            index += 1
            continue
        if token == "--":
            after_options = True
            index += 1
            continue
        if token.startswith("--"):
            name = token.split("=", 1)[0]
            if "=" not in token and name in MAKE_OPTIONS_WITH_ARG:
                index += 2
            else:
                index += 1
            continue
        if token.startswith("-") and token != "-":
            if token in ("-C", "-f", "-o", "-W", "-I", "-l"):
                index += 2
                continue
            if token == "-j":
                index += 2 if index + 1 < len(args) and args[index + 1].isdigit() else 1
                continue
            index += 1
            continue
        goals.append(token)
        index += 1
    return "test" in goals


def classify(argv, exe):
    if not argv:
        return None
    name = basename(exe or argv[0])
    if PYTHON.match(name):
        script, index = python_script(argv)
        if not script:
            return None
        if path_ends(script, "tools/verify_leaf.py"):
            return "verifier"
        if path_ends(script, "tools/test_suite.py"):
            mode = first_positional(argv[index + 1:], TEST_SUITE_OPTIONS_WITH_ARG)
            if mode in SUITE_MODES:
                return "suite"
            return None
        if path_ends(script, "tools/landing_gate.py"):
            command = first_positional(argv[index + 1:], set())
            if command == "land":
                return "landing"
        return None
    if name in SHELLS:
        script, _ = shell_script(argv)
        if script and path_ends(script, "tests/play/check_play.sh"):
            return "play"
        return None
    if name in ("make", "gmake", "bmake") or name.startswith("make-"):
        if make_has_test_goal(argv):
            return "make-test"
    return None


def process_kinds():
    counts = {}
    own = os.getpid()
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        if pid == own:
            continue
        argv = read_cmdline(pid)
        if not argv:
            continue
        kind = classify(argv, read_exe(pid, argv[0]))
        if kind:
            counts[kind] = counts.get(kind, 0) + 1
    return counts


def main():
    counts = process_kinds()
    busy = sum(counts.values())
    kinds = ",".join(f"{name}:{counts[name]}" for name in sorted(counts))
    print(f"quiet-machine busy={busy} kinds={kinds}")
    return 0 if busy == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
