#!/usr/bin/env python3
"""Control for the core partition guard: the nine part files equal
core_segments.txt; dropping a segment or duplicating one makes the guard FAIL
with a line naming the segment."""

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def run(guard, sandbox):
    result = subprocess.run([sys.executable, str(guard),
                             "--core", str(sandbox / "core_segments.txt"),
                             "--parts-dir", str(sandbox / "parts")],
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    return result.returncode, result.stdout.strip()


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-core-parts"
    guard = root / "tests" / "infra" / "check_core_parts.py"
    if not guard.is_file():
        print(f"FAIL: check-core-selection has no part-file guard ({guard} missing)")
        return 1
    shutil.rmtree(work, ignore_errors=True)
    sandbox = work / "sandbox"
    (sandbox / "parts").mkdir(parents=True)
    shutil.copy2(root / "tests" / "infra" / "core_segments.txt", sandbox / "core_segments.txt")
    for path in (root / "tests" / "infra").glob("core_segments_smoke_*.txt"):
        shutil.copy2(path, sandbox / "parts" / path.name)
    failures = []
    code, out = run(guard, sandbox)
    if code != 0:
        failures.append(f"unchanged copy failed: {out}")
    menu = sandbox / "parts" / "core_segments_smoke_menu.txt"
    original = menu.read_text(encoding="utf-8")
    lines = original.splitlines()
    dropped = lines[0].split()
    dropped_label = " ".join(dropped[:3])
    menu.write_text("\n".join(lines[1:]) + "\n", encoding="utf-8")
    code, out = run(guard, sandbox)
    if code == 0 or dropped_label not in out or "FAIL:" not in out:
        failures.append(f"dropping '{dropped_label}' was not a FAIL naming it: rc={code} out={out}")
    menu.write_text(original, encoding="utf-8")
    time_file = sandbox / "parts" / "core_segments_smoke_time.txt"
    time_original = time_file.read_text(encoding="utf-8")
    time_file.write_text(time_original.rstrip("\n") + "\n" + lines[0] + "\n", encoding="utf-8")
    code, out = run(guard, sandbox)
    if code == 0 or dropped_label not in out or "FAIL:" not in out or "duplicate" not in out:
        failures.append(f"duplicating '{dropped_label}' was not a FAIL naming it: rc={code} out={out}")
    time_file.write_text(time_original, encoding="utf-8")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(f"PASS: control-core-parts baseline=pass dropped='{dropped_label}'=FAIL duplicated=FAIL")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
