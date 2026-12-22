#!/usr/bin/env python3
"""Keep the repository small. When a limit is in the way, delete something: only the owner raises one."""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOP_LEVEL = {
    *(".clang-format", ".clang-tidy", ".github", ".gitignore", "ruff.toml"),
    *("Makefile", "dev", "flake.lock", "flake.nix", "play"),
    *("AGENTS.md", "CLAUDE.md", "LICENSE", "LICENSES", "README.md", "THIRD_PARTY.md"),
    *("db", "movies", "rom", "src", "tests", "tools", "translator", "web"),
}
DOCUMENTS = {"AGENTS.md": 60, "CLAUDE.md": 1, "README.md": 40, "THIRD_PARTY.md": 20}
# These grow with the decompilation, or are data.
NOT_CODE = ("src/game/", "movies/", "db/", "LICENSE", "translator/Cargo.lock", "flake.lock")
TOTAL_LINES = 39000
FILE_LINES = 1000
# Lower a number when its file shrinks, and drop the line at FILE_LINES.
LONG_FILES = {
    "tools/verify/leaf.py": 5676,
    "tools/verify/harness.c": 3618,
    "translator/src/wasm_emit/parse.rs": 2530,
    "tools/verify/hardware.py": 1314,
    "translator/src/m68k_core/decode.rs": 1108,
    "translator/src/wasm_emit/codegen.rs": 1100,
    "tools/verify/m68k/decode.py": 1044,
}


# Fix what a check finds. Silencing it is the owner's decision.
SILENCED = re.compile(rb"#\s*noqa|NOLINT|ast-grep-ignore|clang-format off|rustfmt::skip|#!?\[(allow|expect)\(")


def git(*arguments):
    return subprocess.run(["git", *arguments], cwd=ROOT, capture_output=True, text=True, check=True).stdout


def file_problems(name, lines):
    if name.split("/")[0] not in TOP_LEVEL:
        yield "a new top-level entry"
    limit = None if name.startswith(NOT_CODE) else LONG_FILES.get(name, FILE_LINES)
    if name.endswith((".md", ".rst", ".adoc")):
        limit = DOCUMENTS.get(name)
        if limit is None:
            yield "put this in names, types and checks, not in a document"
    if limit is not None and lines > limit:
        yield "%d lines, at most %d" % (lines, limit)


def main():
    names = [name for name in git("ls-files", "-co", "--exclude-standard").splitlines() if (ROOT / name).is_file()]
    lines = {name: (ROOT / name).read_bytes().count(b"\n") for name in names}
    problems = ["%s: %s" % (name, problem) for name in names for problem in file_problems(name, lines[name])]
    others = (name for name in names if name != "tests/limits.py")
    problems += ["%s: silences a check" % name for name in others if SILENCED.search((ROOT / name).read_bytes())]
    total = sum(count for name, count in lines.items() if not name.startswith(NOT_CODE))
    if total > TOTAL_LINES:
        problems.append("%d lines of code, tests and tools, at most %d" % (total, TOTAL_LINES))
    if problems:
        print(*problems, sep="\n")
        sys.exit("FAIL: limits, delete something first")
    print("PASS: limits, %d of %d lines" % (total, TOTAL_LINES))

    worktrees = git("worktree", "list").count("\n")
    if worktrees > 10:
        print("%d worktrees: remove the merged ones with `git worktree remove`" % worktrees)


if __name__ == "__main__":
    main()
