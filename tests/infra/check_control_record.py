#!/usr/bin/env python3
"""Control for the record and the developer's loop: a stamp already present is
not used by the record (executed equals listed), the record fails on a budget
other than 300 after running its checks, a suite line prints unchanged=0, and a
random check with a planted stamp file is still run."""

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SHAPE = re.compile(
    r"^PASS: suites-record suites=1 checks=2 distinct=2 executed=2 listed=2 budget=300 "
    r"over_300=none unchanged=0 whole_corpus=not_run hand_corpus=not_run total_s=[0-9]+ "
    r"captures_made=2$")


def count(path):
    return len(path.read_text().splitlines()) if path.exists() else 0


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-record"
    shutil.rmtree(work, ignore_errors=True)
    sb = work / "sandbox"
    sb.mkdir(parents=True)
    (sb / "Makefile").write_text(
        "check-stamped:\n\t@echo run >> runs.txt; sleep 2; echo \"PASS: check-stamped ok=1\"; "
        "echo \"reference captures: hit=1 captured=2\" >&2\n"
        "check-rand:\n\t@echo rand >> rand-runs.txt; echo \"PASS: check-rand ok=1\"\n")
    (sb / "checks.txt").write_text(
        "check-stamped 1 10 beta plain\ncheck-rand 1 10 beta plain random\n")
    (sb / "inputs.txt").write_text("check-stamped a.txt\ncheck-rand a.txt\n")
    (sb / "a.txt").write_text("ok\n")
    runner = [sys.executable, str(root / "tools" / "test_suite.py")]
    common = ["--root", str(sb), "--table", str(sb / "checks.txt"), "--inputs", str(sb / "inputs.txt"),
              "--times-dir", str(sb / "times"), "--baseline", str(sb / "none.txt")]
    failures = []
    result = subprocess.run(runner + ["beta"] + common + ["--budget", "300"], cwd=sb,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    last = result.stdout.strip().splitlines()[-1] if result.stdout.strip() else ""
    if result.returncode != 0 or "unchanged=0" not in last:
        failures.append(f"developer's loop suite line lacks unchanged=0 or failed: {last}")
    if count(sb / "runs.txt") != 1 or count(sb / "rand-runs.txt") != 1:
        failures.append("first developer loop run did not run both checks")
    stamp = sb / "build" / "test-stamps" / "check-stamped"
    if not stamp.is_file():
        failures.append("first run wrote no stamp for check-stamped")
    rand_stamp = sb / "build" / "test-stamps" / "check-rand"
    rand_stamp.parent.mkdir(parents=True, exist_ok=True)
    rand_stamp.write_text("planted\nPASS: check-rand old\n")
    result = subprocess.run(runner + ["suites-record"] + common, cwd=sb,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    last = result.stdout.strip().splitlines()[-1] if result.stdout.strip() else ""
    if result.returncode != 0 or not SHAPE.match(last):
        failures.append(f"record with a stamp present was not PASS with executed=listed: {last}")
    if not any(line.startswith("state: ") for line in result.stdout.splitlines()):
        failures.append("record printed no state: line")
    table = sb / "build" / "test-times" / "suites-record.txt"
    rows = table.read_text().splitlines() if table.is_file() else []
    if not any(line.startswith("beta 2 2 ") and " captures_made=2 " in line for line in rows):
        failures.append(f"record table has no beta row with captures_made=2: {rows}")
    if "captures_made=2" not in last:
        failures.append(f"record last line lacks captures_made=2: {last}")
    if count(sb / "runs.txt") != 2:
        failures.append(f"record used the stamp: check-stamped ran {count(sb / 'runs.txt') - 1} time(s), want 2")
    if count(sb / "rand-runs.txt") != 2:
        failures.append(f"random check with a planted stamp did not run: count={count(sb / 'rand-runs.txt')}")
    result = subprocess.run(runner + ["suites-record"] + common + ["--budget", "1"], cwd=sb,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    last = result.stdout.strip().splitlines()[-1] if result.stdout.strip() else ""
    if result.returncode == 0 or not last.startswith("FAIL: suites-record"):
        failures.append(f"record under a 1 s budget asked did not FAIL: {last}")
    for phrase in ("budget=300", "executed=2", "listed=2", "unchanged=0"):
        if phrase not in last:
            failures.append(f"record under a 1 s budget lacks '{phrase}': {last}")
    if count(sb / "runs.txt") != 3:
        failures.append(f"record under a 1 s budget did not run the check: count={count(sb / 'runs.txt')}")
    if count(sb / "rand-runs.txt") != 3:
        failures.append("record under a 1 s budget skipped the random check")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print("PASS: control-record stamp_present=ran recorded executed=2 listed=2 budget1=FAIL ran unchanged=0 random_planted=ran captures_made=2")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
