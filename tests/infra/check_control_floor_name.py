#!/usr/bin/env python3
"""Control for check-movies-long-floor's own PASS name: run the real
mk/test.mk recipe with fake game/reference binaries on a tiny 10-frame movie
and floor 0 0; the last line must begin PASS: check-movies-long-floor ; a
planted mk/test.mk without the label argument is caught."""

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import planted_variants

TOOLS = ("ref_pictures.py", "capture_cache.py", "frame_pictures.py", "run_jobs.py", "slot_pool.py")


def floor_case(root, mk_source, work):
    shutil.rmtree(work, ignore_errors=True)
    sb = work / "sandbox"
    for sub in ("bin", "oracle", "rom", "tools", "mk", "tests/ref_pictures",
                "tests/infra", "movies/long"):
        (sb / sub).mkdir(parents=True)
    for name in TOOLS:
        shutil.copy2(root / "tools" / name, sb / "tools" / name)
    fake = root / "tests" / "infra" / "fake_capture.py"
    for target in (sb / "bin" / "headless", sb / "oracle" / "refemu"):
        shutil.copy2(fake, target)
        target.chmod(0o755)
    (sb / "rom" / "rom").write_text("fake rom\n")
    (sb / "movies" / "long" / "owner_round2_20261215.txt").write_text("# frames: 10\n0 .\n")
    (sb / "tests" / "ref_pictures" / "floors_long_sound.txt").write_text(
        "long/owner_round2_20261215 0 0\n")
    (sb / "tests" / "ref_pictures" / "floors_long.txt").write_text("# no held floor\n")
    shutil.copy2(mk_source, sb / "mk" / "test.mk")
    (sb / "Makefile").write_text(
        "BUILD := build\nTEST_BUDGET ?= 300\nTEST_FAST_BUDGET ?= 120\n"
        "HEADLESS_BIN := bin/headless\nORACLE := oracle\nROM := rom/rom\n"
        f"include {sb / 'mk' / 'test.mk'}\n")
    result = subprocess.run(["make", "--no-print-directory", "-f", str(sb / "Makefile"),
                             "check-movies-long-floor"], cwd=sb,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    lines = [line.strip() for line in result.stdout.splitlines() if line.strip()]
    last = lines[-1] if lines else ""
    if result.returncode != 0:
        return f"recipe exited {result.returncode} last={last!r}"
    if not last.startswith("PASS: check-movies-long-floor "):
        return f"last line lacks PASS: check-movies-long-floor prefix: {last!r}"
    if "sound=long/owner_round2_20261215:10/10" not in last:
        return f"last line lacks the sound result field: {last!r}"
    return None


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-floor-name"
    shutil.rmtree(work, ignore_errors=True)
    failure = floor_case(root, root / "mk" / "test.mk", work / "real")
    if failure:
        print(f"FAIL: control-floor-name {failure}")
        return 1
    planted_mk = work / "planted-test.mk"
    planted_variants.write_floor_label_missing(root / "mk" / "test.mk", planted_mk)
    planted_failure = floor_case(root, planted_mk, work / "planted")
    if not planted_failure:
        print("FAIL: control-floor-name planted mk/test.mk without the label was not caught")
        return 1
    caught = f"FAIL: control-floor-name {planted_failure}"
    print(f"planted fault caught floor-name: {caught}")
    print(f"PASS: control-floor-name cases=1 planted_caught=yes caught=\"{caught}\"")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
