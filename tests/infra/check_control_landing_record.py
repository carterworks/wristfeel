#!/usr/bin/env python3
"""Control for landing-record: passing stand-ins print a landing-record PASS
line with both corpora PASS; failing whole/hand stand-ins print landing-record
FAIL lines with the matching corpus FAIL and non-zero exit; empty WHOLE_CORPUS=
or HAND_CORPUS= command-line values do not turn either corpus off; and a
planted runner that ignores forced corpora is caught."""

import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import planted_variants

MAKEFILE = (
    "check-ok:\n\t@echo \"PASS: check-ok ok=1\"\n"
    "check-ref-pictures-corpus:\n"
    "\t@if [ \"$$WHOLE_MODE\" = fail ]; then echo \"FAIL: check-ref-pictures-corpus stand-in\"; exit 1; fi; "
    "echo whole >> whole-runs.txt; echo \"PASS: check-ref-pictures-corpus ok=1\"\n"
    "check-hand-corpus:\n"
    "\t@if [ \"$$HAND_MODE\" = fail ]; then echo \"FAIL: check-hand-corpus stand-in\"; exit 1; fi; "
    "echo hand >> hand-runs.txt; echo \"PASS: check-hand-corpus ok=1\"\n")


def run_record(runner, sb, extra=(), modes=None):
    base = [sys.executable, str(runner), "landing-record",
            "--root", str(sb), "--table", str(sb / "checks.txt"),
            "--inputs", str(sb / "inputs.txt"),
            "--times-dir", str(sb / "times"), "--baseline", str(sb / "none.txt")]
    env = dict(os.environ)
    env.pop("WHOLE_MODE", None)
    env.pop("HAND_MODE", None)
    if modes:
        env.update(modes)
    result = subprocess.run(base + list(extra), cwd=sb, env=env,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    lines = [line.strip() for line in result.stdout.splitlines() if line.strip()]
    return result.returncode, (lines[-1] if lines else ""), result.stdout


def cases(root, runner, work):
    shutil.rmtree(work, ignore_errors=True)
    sb = work / "sandbox"
    sb.mkdir(parents=True)
    (sb / "Makefile").write_text(MAKEFILE)
    (sb / "checks.txt").write_text("check-ok 1 10 pass-suite plain\n")
    (sb / "inputs.txt").write_text("# none\n")
    failures = []
    fail_re = re.compile(r"^FAIL: landing-record ")
    pass_re = re.compile(
        r"^PASS: landing-record suites=1 checks=1 distinct=1 executed=1 listed=1 "
        r"budget=300 over_300=none unchanged=0 whole_corpus=PASS hand_corpus=PASS "
        r"total_s=[0-9]+ captures_made=0$")
    rc, last, out = run_record(runner, sb)
    if rc != 0 or not pass_re.match(last):
        failures.append(f"passing stand-ins gave rc={rc} last={last!r}")
    table = sb / "build" / "test-times" / "suites-record.txt"
    if not table.is_file():
        failures.append("landing-record wrote no build/test-times/suites-record.txt")
    else:
        rows = table.read_text().splitlines()
        if not any(line.startswith("check-ref-pictures-corpus ")
                   for line in rows) or not any(line.startswith("check-hand-corpus ")
                                                for line in rows):
            failures.append(f"landing-record table lacks a corpus row: {rows}")
    rc, last, out = run_record(runner, sb, ["--whole-corpus", "", "--hand-corpus", ""])
    if rc != 0 or not pass_re.match(last) or "whole_corpus=PASS" not in last \
            or "hand_corpus=PASS" not in last:
        failures.append(f"empty corpus arguments turned a corpus off: rc={rc} last={last!r}")
    rc, last, out = run_record(runner, sb, modes={"WHOLE_MODE": "fail"})
    if rc == 0 or not last.startswith("FAIL: landing-record ") or "whole_corpus=FAIL" not in last \
            or "hand_corpus=PASS" not in last:
        failures.append(f"failing whole stand-in wrong: rc={rc} last={last!r}")
    rc, last, out = run_record(runner, sb, modes={"HAND_MODE": "fail"})
    if rc == 0 or not last.startswith("FAIL: landing-record ") or "hand_corpus=FAIL" not in last \
            or "whole_corpus=PASS" not in last:
        failures.append(f"failing hand stand-in wrong: rc={rc} last={last!r}")
    return failures


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-landing-record"
    shutil.rmtree(work, ignore_errors=True)
    failures = cases(root, root / "tools" / "test_suite.py", work / "real")
    if failures:
        for failure in failures:
            print(f"FAIL: control-landing-record {failure}")
        return 1
    planted_tools = work / "planted-tools"
    shutil.copytree(root / "tools", planted_tools)
    planted = planted_tools / "test_suite.py"
    planted_variants.write_landing_record_ignores_corpora(root / "tools" / "test_suite.py", planted)
    planted_failures = cases(root, planted, work / "planted")
    if not planted_failures:
        print("FAIL: control-landing-record planted runner ignoring forced corpora was not caught")
        return 1
    caught = f"FAIL: control-landing-record {planted_failures[0]}"
    print(f"planted fault caught landing-record: {caught}")
    print(f"PASS: control-landing-record cases=5 planted_caught=yes caught=\"{caught}\"")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
