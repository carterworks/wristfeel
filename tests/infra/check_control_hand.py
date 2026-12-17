#!/usr/bin/env python3
"""Control for HAND_CORPUS=1, WHOLE_CORPUS=1 and invalid corpus arguments in
suites-record, using passing and failing stand-ins."""

import argparse
import os
import re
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
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-hand"
    shutil.rmtree(work, ignore_errors=True)
    sb = work / "sandbox"
    sb.mkdir(parents=True)
    (sb / "Makefile").write_text(
        "check-ok:\n\t@echo \"PASS: check-ok ok=1\"\n"
        "check-ref-pictures-corpus:\n"
        "\t@if [ \"$$WHOLE_MODE\" = fail ]; then echo \"FAIL: check-ref-pictures-corpus stand-in\"; exit 1; fi; "
        "echo \"PASS: check-ref-pictures-corpus ok=1\"\n"
        "check-hand-corpus:\n"
        "\t@if [ \"$$HAND_MODE\" = fail ]; then echo \"FAIL: check-hand-corpus stand-in\"; exit 1; fi; "
        "echo \"PASS: check-hand-corpus ok=1\"\n")
    (sb / "checks.txt").write_text("check-ok 1 10 pass-suite plain\n")
    (sb / "inputs.txt").write_text("# none\n")
    base = [sys.executable, str(root / "tools" / "test_suite.py"), "suites-record",
            "--root", str(sb), "--table", str(sb / "checks.txt"), "--inputs", str(sb / "inputs.txt"),
            "--times-dir", str(sb / "times"), "--baseline", str(sb / "none.txt")]
    env = dict(os.environ)
    env.pop("WHOLE_MODE", None)
    env.pop("HAND_MODE", None)
    failures = []

    def run(extra, modes=None):
        run_env = dict(env)
        if modes:
            run_env.update(modes)
        result = subprocess.run(base + extra, cwd=sb, env=run_env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True)
        lines = [line.strip() for line in result.stdout.splitlines() if line.strip()]
        return result.returncode, (lines[-1] if lines else ""), result.stdout

    rc, last, out = run([])
    want = re.compile(r"^PASS: suites-record suites=1 checks=1 distinct=1 executed=1 listed=1 budget=300 "
                      r"over_300=none unchanged=0 whole_corpus=not_run hand_corpus=not_run total_s=[0-9]+ "
                      r"captures_made=0$")
    if rc != 0 or not want.match(last):
        failures.append(f"plain record line wrong: {last}")
    rc, last, out = run(["--hand-corpus", "1"], {"HAND_MODE": "fail"})
    if rc == 0 or not last.startswith("FAIL: suites-record") or "hand_corpus=FAIL" not in last:
        failures.append(f"failing hand-corpus stand-in did not FAIL hand_corpus: {last}")
    table = sb / "build" / "test-times" / "suites-record.txt"
    if not table.is_file() or not any(line.startswith("check-hand-corpus 1 ")
                                      for line in table.read_text().splitlines()):
        failures.append("failing hand-corpus stand-in wrote no check-hand-corpus row")
    rc, last, out = run(["--hand-corpus", "1"])
    if rc != 0 or not last.startswith("PASS: suites-record") or "hand_corpus=PASS" not in last:
        failures.append(f"passing hand-corpus stand-in did not PASS hand_corpus: {last}")
    rc, last, out = run(["--hand-corpus", "yes"])
    if rc == 0 or not last.startswith("FAIL: suites-record") or "hand_corpus=FAIL" not in last:
        failures.append(f"HAND_CORPUS=yes was not an error with hand_corpus=FAIL: {last}")
    rc, last, out = run(["--whole-corpus", "yes"])
    if rc == 0 or not last.startswith("FAIL: suites-record") or "whole_corpus=FAIL" not in last:
        failures.append(f"WHOLE_CORPUS=yes was not an error with whole_corpus=FAIL: {last}")
    rc, last, out = run(["--whole-corpus", "1", "--hand-corpus", "1"], {"WHOLE_MODE": "fail"})
    if rc == 0 or not last.startswith("FAIL: suites-record") or "whole_corpus=FAIL" not in last:
        failures.append(f"failing whole-corpus stand-in did not FAIL whole_corpus: {last}")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print("PASS: control-hand hand_fail=FAIL hand_pass=PASS hand_yes=FAIL whole_yes=FAIL whole_fail=FAIL")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
