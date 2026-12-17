#!/usr/bin/env python3
"""Run one registered part of check-indirect-surface: its disjoint slice of the
database's site addresses and its disjoint slice of the selftest cases.  The
whole database is still verified in every part; the figures each part reports
are its own site range, so they sum to the whole check's figures."""

import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RANGES = {
    "low": "0:30000",
    "mid": "30000:40000",
    "high": "40000:50000",
    "top": "50000:1000000",
}
FIELDS = ("proven", "structural", "sibling_excused", "exceeding_writer", "crash_excused",
          "observed_only", "speculative", "unknown", "hand_reviewed", "spec_one_past_end")


def last_line(text):
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    return lines[-1] if lines else ""


def run(command):
    result = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True)
    if result.stdout:
        sys.stdout.write(result.stdout)
        sys.stdout.flush()
    return result.returncode, last_line(result.stdout)


def main(argv):
    part = None
    rest = []
    index = 0
    while index < len(argv):
        if argv[index] == "--part" and index + 1 < len(argv):
            part = argv[index + 1]
            index += 2
        else:
            rest.append(argv[index])
            index += 1
    if part not in RANGES:
        print("FAIL: check-indirect-surface part is unknown: %r" % part)
        return 1
    label = "check-indirect-surface-" + part
    code, line = run([sys.executable, os.path.join(ROOT, "tests", "indirect_surface", "selftest.py")]
                     + rest + ["--part", part])
    match = re.search(r"\bcases=(\d+)", line)
    if code != 0 or not line.startswith("PASS:") or not match:
        print("FAIL: %s selftest" % label)
        return 1
    cases = int(match.group(1))
    code, line = run([sys.executable, os.path.join(ROOT, "tools", "indirect_surface.py"), "check"]
                     + rest + ["--site-range", RANGES[part], "--part", part])
    match = re.search(r"\bsites=(\d+)", line)
    values = {field: re.search(r"\b%s=(\d+)" % field, line) for field in FIELDS}
    if code != 0 or not line.startswith("PASS:") or not match or not all(values.values()):
        print("FAIL: %s check" % label)
        return 1
    figures = " ".join("%s=%s" % (field, values[field].group(1)) for field in FIELDS)
    print("PASS: %s cases=%d sites=%s %s" % (label, cases, match.group(1), figures))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
