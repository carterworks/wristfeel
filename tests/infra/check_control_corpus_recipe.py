#!/usr/bin/env python3
"""Control for check-ref-pictures-corpus: the per-frame map note is printed
before its PASS line, so the check's last line is PASS or FAIL."""

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-corpus-recipe"
    shutil.rmtree(work, ignore_errors=True)
    sb = work / "sandbox"
    for sub in ("bin", "oracle", "rom", "tools", "tests/ref_pictures", "tests/infra"):
        (sb / sub).mkdir(parents=True)
    for name in ("bin/headless", "oracle/refemu", "rom/rom",
                 "tests/ref_pictures/floors.txt", "tests/ref_pictures/floors_sound.txt"):
        (sb / name).write_text("x\n")
    (sb / "tests" / "infra" / "equal_frames.txt").write_text("old map\n")
    (sb / "Makefile").write_text(
        "BUILD := build\nHEADLESS_BIN := bin/headless\nORACLE := oracle\nROM := rom/rom\nCC := true\n"
        f"include {root / 'mk' / 'ref_pictures.mk'}\n")
    (sb / "tools" / "ref_pictures.py").write_text(
        "import pathlib, sys\n"
        "args = sys.argv[1:]\n"
        "idx = args.index('--equal-map') if '--equal-map' in args else -1\n"
        "if idx >= 0:\n"
        "    path = pathlib.Path(args[idx + 1])\n"
        "    path.mkdir(parents=True, exist_ok=True)\n"
        "    (path / 'm1.txt').write_text('m1 held 10 e10\\n')\n"
        "print('check-ref-pictures held=m1:10/10')\n"
        "print('PASS: check-ref-pictures held=m1:10/10 sound=m1:10/10')\n")
    (sb / "tools" / "core_plan.py").write_text(
        "import sys\n"
        "if sys.argv[1] == 'merge-map':\n"
        "    print('m1 held 10 e10')\n"
        "    print('m1 sound 10 e10')\n")
    result = subprocess.run(["make", "--no-print-directory", "-f", str(sb / "Makefile"),
                             "check-ref-pictures-corpus"],
                            cwd=sb, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    lines = [line for line in result.stdout.splitlines() if line.strip()]
    note = "the per-frame map differs from tests/infra/equal_frames.txt"
    failures = []
    if result.returncode != 0:
        failures.append(f"recipe exited {result.returncode}: {result.stdout.strip()}")
    if not lines or not lines[-1].startswith("PASS: check-ref-pictures"):
        failures.append(f"last line is not the PASS line: {lines[-1] if lines else ''}")
    if not any(note in line for line in lines):
        failures.append("the per-frame map differs note was not printed")
    if any(note in line for line in lines) and any(note in line for line in lines[-1:]):
        failures.append("the per-frame map differs note is the last line")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(f"PASS: control-corpus-recipe note_before_pass=yes last='{lines[-1]}'")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
