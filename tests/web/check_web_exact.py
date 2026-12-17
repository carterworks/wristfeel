#!/usr/bin/env python3
"""check-web-exact: the web bundle is linked without hand-written objects.

Every web link record exists and holds no guard string, and no path under
build/web/ names the decompiled side or hand code.
"""

import argparse
import os
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WEB_RECORDS = (
    "build/web/ristar-headless.js.objs",
    "build/web/ristar-web.js.objs",
)
GUARD_STRINGS = ("ristar-decomp", "decomp-obj", "gen-decomp", "src/game/hand")
CONTROL_DIR = "build/work/side-build/control-web"


def scan_record(root, record_rel):
    problems = []
    path = root / record_rel
    if not path.is_file():
        return ["missing web link record %s" % record_rel]
    text = path.read_text(encoding="utf-8", errors="replace")
    entries = [line.strip() for line in text.splitlines() if line.strip()]
    if not entries:
        problems.append("empty web link record %s" % record_rel)
    for guard in GUARD_STRINGS:
        if guard in text:
            problems.append("web link record %s holds guard string %s" % (record_rel, guard))
    return problems


def scan_dir(root):
    problems = []
    files = 0
    directory = root / "build" / "web"
    if not directory.is_dir():
        return ["missing build/web/"], 0
    for current, directories, names in os.walk(directory):
        current_path = Path(current)
        for name in list(directories) + list(names):
            entry = current_path / name
            rel = entry.relative_to(directory).as_posix()
            if entry.is_file():
                files += 1
            for guard in GUARD_STRINGS:
                if guard in rel or guard in name:
                    problems.append("path under build/web/ has guard string %s: %s"
                                    % (guard, rel))
                    break
    return problems, files


def check_main():
    problems = []
    for record in WEB_RECORDS:
        problems.extend(scan_record(ROOT, record))
    dir_problems, files = scan_dir(ROOT)
    problems.extend(dir_problems)
    if problems:
        for problem in problems:
            print("error: %s" % problem)
        print("FAIL: check-web-exact %s" % problems[0])
        return 1
    print("PASS: check-web-exact records=%d files=%d guard_hits=0"
          % (len(WEB_RECORDS), files))
    return 0


def control_main():
    real_record = ROOT / WEB_RECORDS[0]
    if not real_record.is_file():
        print("FAIL: check-web-exact-control missing input %s" % WEB_RECORDS[0])
        return 1
    work = ROOT / CONTROL_DIR
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    cases = []

    case = "web-record-hand-object-added"
    directory = work / case
    directory.mkdir(parents=True)
    record = directory / "ristar-headless.js.objs"
    lines = real_record.read_text(encoding="utf-8").splitlines()
    lines.append("build/web-obj/src/game/hand/fn_AAAAAA/fn_AAAAAA.o")
    record.write_text("\n".join(lines) + "\n", encoding="utf-8")
    cases.append((case, record.relative_to(ROOT).as_posix(), "holds guard string"))

    case = "missing-web-record"
    record = work / case / "ristar-headless.js.objs"
    cases.append((case, record.relative_to(ROOT).as_posix(), "missing web link record"))

    failed_as_expected = 0
    for case, record_rel, expected in cases:
        problems = scan_record(ROOT, record_rel)
        if not problems:
            print("FAIL: check-web-exact-control case %s passed" % case)
            return 1
        matched = [problem for problem in problems if expected in problem]
        if not matched:
            print("FAIL: check-web-exact-control case %s failed for another reason: %s"
                  % (case, problems[0]))
            return 1
        failed_as_expected += 1
        print("ok %s failed: %s" % (case, matched[0]))
    print("PASS: check-web-exact-control cases=%d failed_as_expected=%d"
          % (len(cases), failed_as_expected))
    return 0


def main(argv):
    parser = argparse.ArgumentParser(prog="check_web_exact.py")
    parser.add_argument("--control", action="store_true")
    args = parser.parse_args(argv)
    return control_main() if args.control else check_main()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
