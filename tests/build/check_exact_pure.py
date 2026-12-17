#!/usr/bin/env python3
"""check-exact-pure: the exact build is a pure translation.

A scratch copy of the tracked and new-uncommitted source files, without
src/game/hand/ and with the three-field replacement lines removed, is built
from nothing and compared with the checkout's own exact build.
"""

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / "build" / "work" / "side-build" / "exact-pure"
HAND = "src/game/hand/"
GUARD_STRINGS = ("ristar-decomp", "decomp-obj", "gen-decomp", "src/game/hand")
GENERATED = ("build/gen/gen.h", "build/gen/deferred.txt", "build/gen/functions.json")
ALL_BINARIES = ("build/ristar", "build/ristar-headless", "build/ristar-trace",
                "build/ristar-trace-defer")
PART_BINARIES = {
    "all": ALL_BINARIES,
    "game": ("build/ristar", "build/ristar-headless"),
    "trace": ("build/ristar-trace", "build/ristar-trace-defer"),
    "gen": (),
}


def listed_files():
    raw = subprocess.check_output(
        ["git", "ls-files", "-z", "-co", "--exclude-standard"], cwd=ROOT)
    return sorted(name.decode() for name in raw.split(b"\0") if name)


def make_copy(tree):
    if tree.parent.exists():
        shutil.rmtree(tree.parent)
    tree.mkdir(parents=True)
    missing = []
    for rel in listed_files():
        if rel == "src/game/hand" or rel.startswith(HAND):
            continue
        source = ROOT / rel
        if not os.path.lexists(source):
            continue
        destination = tree / rel
        destination.parent.mkdir(parents=True, exist_ok=True)
        if source.is_symlink():
            os.symlink(os.readlink(source), destination)
        elif source.is_dir():
            continue
        else:
            shutil.copy2(source, destination)
        if not os.path.lexists(destination):
            missing.append(rel)
    replacements = tree / "src" / "game" / "replacements.txt"
    kept = []
    for line in replacements.read_text(encoding="utf-8").splitlines(keepends=True):
        fields = line.split()
        if fields and not fields[0].startswith("#") and len(fields) == 3:
            continue
        kept.append(line)
    replacements.write_text("".join(kept), encoding="utf-8")
    rom = tree / "rom" / "ristar.md"
    if rom.exists() or rom.is_symlink():
        rom.unlink()
    os.symlink(os.path.abspath(str(ROOT / "rom" / "ristar.md")), rom)
    return missing


def run_build(tree, part, log_path):
    if part == "all":
        commands = [["./dev", "build"]]
    elif part == "gen":
        commands = [["./dev", "translate"]]
    else:
        targets = list(PART_BINARIES[part])
        commands = [
            ["./dev", "translate"],
            ["./dev", "--", "make", "--no-print-directory"] + targets,
        ]
    with open(log_path, "wb") as log:
        for command in commands:
            log.write(("$ " + " ".join(command) + "\n").encode())
            log.flush()
            result = subprocess.run(command, cwd=tree, stdout=log,
                                    stderr=subprocess.STDOUT)
            if result.returncode != 0:
                return False
    return True


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def compare_files(part, tree):
    rels = []
    if part in ("all", "gen"):
        names = set()
        for base in (ROOT, tree):
            names.update(p.relative_to(base).as_posix()
                         for p in (base / "build" / "gen").glob("gen_*.c"))
        rels.extend(sorted(names))
        rels.extend(GENERATED)
    rels.extend(PART_BINARIES[part])
    compared = 0
    equal = 0
    different = []
    for rel in rels:
        compared += 1
        left = ROOT / rel
        right = tree / rel
        if not left.is_file() or not right.is_file():
            different.append(rel + " (missing)")
            continue
        if left.stat().st_size == right.stat().st_size and digest(left) == digest(right):
            equal += 1
        else:
            different.append(rel)
    return compared, equal, different


def scan_copy_build(tree):
    build = tree / "build"
    matches = []
    if not build.is_dir():
        return matches
    for current, directories, files in os.walk(build):
        current_path = Path(current)
        if current_path == build and "work" in directories:
            directories.remove("work")
        for name in list(directories) + list(files):
            rel = (current_path / name).relative_to(build).as_posix()
            for guard in GUARD_STRINGS:
                if guard in rel or guard in name:
                    matches.append("build/" + rel)
                    break
    return matches


def main(argv):
    parser = argparse.ArgumentParser(prog="check_exact_pure.py")
    parser.add_argument("--part", choices=("all", "gen", "game", "trace"), default="all")
    args = parser.parse_args(argv)
    part = args.part
    name = "check-exact-pure" if part == "all" else "check-exact-pure-" + part
    hand_root = ROOT / "src" / "game" / "hand"
    if not hand_root.is_dir():
        print("FAIL: %s the checkout has no folder src/game/hand/" % name)
        return 1
    hand_dirs = sum(1 for item in hand_root.iterdir() if item.is_dir())
    if hand_dirs == 0:
        print("FAIL: %s the checkout has no folder under src/game/hand/" % name)
        return 1
    part_dir = WORK if part == "all" else WORK / part
    tree = part_dir / "tree"
    missing = make_copy(tree)
    if missing:
        print("FAIL: %s listed files missing from the copy: %s"
              % (name, " ".join(missing[:10])))
        return 1
    copy_hand_dirs = 0
    if (tree / "src" / "game" / "hand").is_dir():
        copy_hand_dirs = sum(1 for item in (tree / "src" / "game" / "hand").iterdir()
                             if item.is_dir())
    if copy_hand_dirs != 0:
        print("FAIL: %s copy has %d hand directories" % (name, copy_hand_dirs))
        return 1
    log_path = part_dir / "build.log"
    if not run_build(tree, part, log_path):
        tail = log_path.read_text(encoding="utf-8", errors="replace").splitlines()[-20:]
        for line in tail:
            print(line)
        print("FAIL: %s build in the copy failed (log %s)"
              % (name, log_path.relative_to(ROOT)))
        return 1
    compared, equal, different = compare_files(part, tree)
    matches = scan_copy_build(tree)
    if different:
        for rel in different:
            print("error: differs %s" % rel)
        print("FAIL: %s %d file(s) differ from the checkout: %s"
              % (name, len(different), " ".join(different[:10])))
        return 1
    if matches:
        for path in matches:
            print("error: copy path has a guard string: %s" % path)
        print("FAIL: %s %d decompiled path(s) in the copy build"
              % (name, len(matches)))
        return 1
    print("PASS: %s compared=%d equal=%d hand_dirs_in_checkout=%d "
          "hand_dirs_in_copy=0 decomp_paths_in_copy=0"
          % (name, compared, equal, hand_dirs))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
