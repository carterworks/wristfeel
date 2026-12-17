#!/usr/bin/env python3
"""Content stamps of checks: a check whose declared inputs have not changed since
it last passed need not run again (docs/notes/test_speed.md, "Stamps").

    stamp_inputs.py key CHECK                  the stamp of CHECK's inputs now
    stamp_inputs.py trace CHECK [CHECK...]     run each under strace; FAIL if it reads a
                                               repository file its inputs do not cover

tests/infra/check_inputs.txt names the inputs, one line per check (more lines add
more): `CHECK PATTERN...`, each pattern a file, a directory (everything below it)
or a glob, relative to the repository.  A check without a line is never stamped.
The stamp is the SHA-256 of the check's name, the stamp format and every matched
file's path and content, so any changed byte, any added or removed file under a
pattern, changes it.

`trace` is the proof that a list is complete: it runs `make CHECK` under
`strace -f`, keeps every file inside the repository the check opened for reading
and had not itself written first, and fails naming each one no pattern covers.
"""

import fnmatch
import glob
import hashlib
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INPUTS = ROOT / "tests" / "infra" / "check_inputs.txt"
FORMAT = "check-stamp 1"
NOT_INPUTS = ("build/work/", "build/test-logs/", "build/test-times/", "build/test-stamps/",
              ".git/", "build/.locks/", "build/cache/")
SETTINGS = ("ONLY", "SEED", "VERIFY_SEED", "VERIFY_SEED_FILE", "VERIFY_SEED_INDEX",
            "MOVIE", "MOVIES", "REFRESH", "SERIAL", "SAMPLE_SEED",
            "RISTAR_CHECK_GEN", "RISTAR_JOBS", "RISTAR_MEM_BUDGET_MB")


def settings():
    return {name: os.environ.get(name, "") for name in SETTINGS}


def narrowed(values):
    return any(values.get(name) for name in SETTINGS)


def declared(path=INPUTS):
    patterns = {}
    for number, line in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        text = line.split("#", 1)[0].split()
        if not text:
            continue
        if len(text) < 2:
            raise SystemExit(f"{path}:{number}: want CHECK PATTERN...")
        patterns.setdefault(text[0], []).extend(text[1:])
    return patterns


def cache_file(path):
    return path.name.endswith(".pyc") or "__pycache__" in path.parts


def expand(patterns, root=ROOT):
    files = set()
    missing = []
    for pattern in patterns:
        full = Path(root) / pattern
        if full.is_dir():
            files.update(p for p in full.rglob("*") if p.is_file() and not cache_file(p))
        elif any(ch in pattern for ch in "*?["):
            files.update(Path(p) for p in glob.glob(str(full), recursive=True)
                         if Path(p).is_file() and not cache_file(Path(p)))
        elif full.is_file():
            if not cache_file(full):
                files.add(full)
        else:
            missing.append(pattern)
    return sorted(files), missing


def key(check, patterns, root=ROOT, values=None):
    if values is None:
        values = settings()
    digest = hashlib.sha256(f"{FORMAT}\n{check}\n".encode())
    for name in SETTINGS:
        digest.update(f"setting {name}={values.get(name, '')}\n".encode())
    files, missing = expand(patterns, root)
    for path in files:
        digest.update(f"{path.relative_to(root)}\n".encode())
        with open(path, "rb") as handle:
            for block in iter(lambda: handle.read(1 << 20), b""):
                digest.update(block)
    for pattern in missing:
        digest.update(f"missing {pattern}\n".encode())
    return digest.hexdigest()


def covered(relative, patterns):
    for pattern in patterns:
        if relative == pattern or relative.startswith(pattern.rstrip("/") + "/"):
            return True
        if fnmatch.fnmatch(relative, pattern):
            return True
    return False


OPEN = re.compile(r'^(\d+)\s+(?:open|openat|openat2)\((?:[^,]+, )?"([^"]+)", ([A-Z_|]+)')
EXEC = re.compile(r'^(\d+)\s+execve\("([^"]+)"')
RENAME = re.compile(r'^(\d+)\s+rename(?:at2?)?\((?:[^,]+, )?"[^"]+", (?:[^,]+, )?"([^"]+)".*= 0$')
CLONE = re.compile(r'^(\d+)\s+(?:clone|clone3|fork|vfork)\(.*= (\d+)$')


def trace(check, patterns):
    with tempfile.TemporaryDirectory() as scratch:
        log = os.path.join(scratch, "strace")
        result = subprocess.run(["strace", "-f", "-qq", "-e",
                                 "trace=open,openat,openat2,rename,renameat,renameat2,execve,clone,clone3,fork,vfork", "-o", log,
                                 "make", "--no-print-directory", check],
                                cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        # Files make opens itself (makefiles, .d dependency lists) decide what is
        # rebuilt, not what the check computes; the prerequisites it builds are the
        # inputs that matter, and the check's own processes open those.
        written, read, program = set(), [], {}
        with open(log, "r", errors="replace") as handle:
            for line in handle:
                started = EXEC.match(line)
                if started:
                    program[started.group(1)] = os.path.basename(started.group(2))
                    continue
                forked = CLONE.match(line)
                if forked:
                    program.setdefault(forked.group(2), program.get(forked.group(1), ""))
                    continue
                renamed = RENAME.match(line)
                if renamed:
                    name = renamed.group(2)
                    path = name if name.startswith("/") else os.path.join(ROOT, name)
                    written.add(os.path.relpath(os.path.normpath(path), ROOT))
                    continue
                match = OPEN.match(line)
                if not match or "= -1" in line:
                    continue
                pid, name, flags = match.groups()
                if program.get(pid) == "make":
                    continue
                path = os.path.normpath(os.path.join(ROOT, name)) if not name.startswith("/") else name
                if not path.startswith(str(ROOT) + "/"):
                    continue
                relative = os.path.relpath(path, ROOT)
                cached = re.match(r"(.*)/__pycache__/([^./]+)\.[^/]*\.pyc$", relative)
                if cached:
                    relative = f"{cached.group(1)}/{cached.group(2)}.py"
                    path = str(ROOT / relative)
                if "O_WRONLY" in flags or "O_RDWR" in flags or "O_CREAT" in flags:
                    written.add(relative)
                elif relative not in written and os.path.isfile(path):
                    read.append(relative)
    uncovered = sorted({r for r in read if not r.startswith(NOT_INPUTS) and not covered(r, patterns)})
    return result.returncode, result.stdout.strip().splitlines()[-1:] or [""], uncovered, len(set(read))


def main(argv):
    if len(argv) >= 2 and argv[0] == "key":
        patterns = declared().get(argv[1])
        print(key(argv[1], patterns) if patterns else "-")
        return 0
    if len(argv) >= 2 and argv[0] == "trace":
        table = declared()
        failures = []
        for check in argv[1:]:
            patterns = table.get(check)
            if not patterns:
                failures.append(f"{check} has no inputs line")
                continue
            code, last, uncovered, count = trace(check, patterns)
            if code != 0:
                failures.append(f"{check} did not pass under strace: {last[0]}")
            for relative in uncovered:
                print(f"{check}: reads {relative}, which tests/infra/check_inputs.txt does not cover")
            if uncovered:
                failures.append(f"{check} reads {len(uncovered)} undeclared file(s)")
            else:
                print(f"ok {check}: every one of the {count} repository files it read is a declared input")
        if failures:
            print("FAIL: check-stamp-inputs " + "; ".join(failures))
            return 1
        print(f"PASS: check-stamp-inputs checks={len(argv) - 1}")
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
