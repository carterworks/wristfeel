#!/usr/bin/env python3
"""Control that a check exiting 0 without a last PASS: line fails its suite, while
a PASS: line naming another name is still a PASS."""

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
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-verdict"
    shutil.rmtree(work, ignore_errors=True)
    sb = work / "sandbox"
    sb.mkdir(parents=True)
    (sb / "Makefile").write_text(
        "check-silent:\n\t@:\n"
        "check-failzero:\n\t@echo \"FAIL: check-failzero\"; exit 0\n"
        "check-pass-fail:\n\t@echo \"PASS: check-pass-fail\"; echo \"FAIL: check-pass-fail\"\n"
        "check-good:\n\t@echo \"PASS: check-good ok=1\"\n"
        "check-different:\n\t@echo \"PASS: another-name ok=1\"\n")
    (sb / "checks.txt").write_text(
        "check-silent 1 10 demo plain\ncheck-failzero 1 10 demo plain\n"
        "check-pass-fail 1 10 demo plain\ncheck-good 1 10 demo plain\n"
        "check-different 1 10 demo plain\n")
    (sb / "inputs.txt").write_text("# none\n")
    result = subprocess.run(
        [sys.executable, str(root / "tools" / "test_suite.py"), "demo", "--root", str(sb),
         "--table", str(sb / "checks.txt"), "--inputs", str(sb / "inputs.txt"),
         "--times-dir", str(sb / "times"), "--baseline", str(sb / "none.txt"), "--budget", "300"],
        cwd=sb, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    out = result.stdout
    last = out.strip().splitlines()[-1] if out.strip() else ""
    failures = []
    if result.returncode == 0 or not last.startswith("FAIL: demo"):
        failures.append(f"suite passed with checks that exited 0 without PASS: {last}")
    for name in ("check-silent", "check-failzero", "check-pass-fail"):
        if name not in last:
            failures.append(f"FAIL line does not name {name}: {last}")
    for name in ("check-good", "check-different"):
        if name in last:
            failures.append(f"FAIL line wrongly names {name}: {last}")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(f"PASS: control-verdict silent=FAIL failzero=FAIL pass-fail=FAIL different-name=PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
