#!/usr/bin/env python3
"""Control for the four texts that say what the whole corpus is: the runner's
test not_run reason, the pictures suite scope, the planner's never_sampled note
and docs/STATUS.md line 797; and for no stale claim that the pictures suite
holds the corpus under tests/infra, tools or docs/notes/test_speed.md."""

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def run(command, cwd):
    result = subprocess.run(command, cwd=cwd, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True)
    return result.returncode, result.stdout


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-texts"
    shutil.rmtree(work, ignore_errors=True)
    (work / "table").mkdir(parents=True)
    failures = []
    makefile = work / "table" / "Makefile"
    makefile.write_text(
        "check-fast:\n\t@echo ran-fast; echo \"PASS: check-fast ok=1\"\n"
        "check-web:\n\t@echo ran-web; echo \"PASS: check-web ok=1\"\n"
        "check-pics:\n\t@echo ran-pics; echo \"PASS: check-pics ok=1\"\n")
    (work / "table" / "checks.txt").write_text(
        "check-fast 1 10 fast plain\ncheck-web 1 10 web plain\ncheck-pics 1 10 pictures plain\n")
    (work / "table" / "inputs.txt").write_text("# none\n")
    base = [sys.executable, str(root / "tools" / "test_suite.py")]
    common = ["--root", str(work / "table"), "--table", str(work / "table" / "checks.txt"),
              "--inputs", str(work / "table" / "inputs.txt"), "--times-dir", str(work / "table" / "times"),
              "--baseline", str(work / "table" / "none.txt"), "--budget", "300"]
    code, out = run(base + ["test"] + common, work)
    line = out.strip().splitlines()[-1] if out.strip() else ""
    for phrase in ("core-selection check", "replays no frame", "./dev suites-record WHOLE_CORPUS=1",
                   "./dev check-ref-pictures-corpus", "exact-smoke-*"):
        if phrase not in line:
            failures.append(f"test not_run line lacks '{phrase}': {line}")
    if "whole corpus: run at every landing" in line:
        failures.append(f"test not_run line keeps the old false text: {line}")
    code, out = run(base + ["pictures"] + common, work)
    line = out.strip().splitlines()[-1] if out.strip() else ""
    if not line.startswith("PASS: pictures"):
        failures.append(f"pictures suite did not pass: {line}")
    for phrase in ("core-selection check", "replays no frame", "./dev suites-record WHOLE_CORPUS=1",
                   "./dev check-ref-pictures-corpus"):
        if phrase not in line:
            failures.append(f"pictures scope lacks '{phrase}': {line}")
    if "core parts and the sample, not the whole corpus" in line:
        failures.append(f"pictures scope keeps the old false text: {line}")

    plan_tree = work / "plan-tree"
    (plan_tree / "tools").mkdir(parents=True)
    shutil.copy2(root / "tools" / "core_plan.py", plan_tree / "tools" / "core_plan.py")
    shutil.copytree(root / "movies", plan_tree / "movies")
    (plan_tree / "tests" / "infra").mkdir(parents=True)
    (plan_tree / "tests" / "ref_pictures").mkdir(parents=True)
    for name in ("equal_frames.txt", "core_strata.txt", "pinned.txt", "core_segments.txt"):
        shutil.copy2(root / "tests" / "infra" / name, plan_tree / "tests" / "infra" / name)
    for path in (root / "tests" / "infra").glob("core_segments_smoke_*.txt"):
        shutil.copy2(path, plan_tree / "tests" / "infra" / path.name)
    for name in ("floors.txt", "floors_sound.txt"):
        shutil.copy2(root / "tests" / "ref_pictures" / name, plan_tree / "tests" / "ref_pictures" / name)
    code, out = run([sys.executable, "tools/core_plan.py", "plan", "--seed", "1",
                     "--sample-frames", "1200", "--out", str(plan_tree / "plan.txt")], plan_tree)
    summary = out.strip().splitlines()[-1] if out.strip() else ""
    if code != 0:
        failures.append(f"core_plan plan failed: {summary}")
    else:
        for phrase in ("whole corpus", "./dev suites-record WHOLE_CORPUS=1",
                       "./dev check-ref-pictures-corpus"):
            if phrase not in summary:
                failures.append(f"planner note lacks '{phrase}': {summary}")
        if "test-pictures" in summary:
            failures.append(f"planner note still says test-pictures: {summary}")

    status_path = root / "docs" / "STATUS.md"
    status = [line for line in status_path.read_text(encoding="utf-8").splitlines()
              if line.startswith("- The sampled picture check")]
    if not status:
        failures.append("docs/STATUS.md has no sampled picture check line")
    else:
        text = status[0]
        for phrase in ("core-selection", "./dev suites-record WHOLE_CORPUS=1",
                       "./dev check-ref-pictures-corpus", "replays no frame"):
            if phrase not in text:
                failures.append(f"STATUS line lacks '{phrase}': {text}")
        if "guard is test-pictures" in text:
            failures.append("STATUS line still says the guard is test-pictures")

    stale = re.compile(r"\bpictures\b.*?\b(?P<verb>holds?|is)\s+(?:the\s+)?whole\s+corpus\b",
                       re.IGNORECASE)
    negations = {"not", "never", "no", "cannot", "can't", "doesn't", "don't", "didn't",
                 "isn't", "aren't", "won't"}

    def stale_claim(line):
        for match in stale.finditer(line):
            before = line[:match.start("verb")].rstrip().lower()
            previous = before.split()[-1] if before.split() else ""
            if previous in negations or previous.endswith("n't"):
                continue
            return True
        return False

    scan = []
    for directory in (root / "tests" / "infra", root / "tools"):
        scan.extend(path for path in sorted(directory.rglob("*"))
                    if path.is_file() and "__pycache__" not in path.parts)
    scan.append(root / "docs" / "notes" / "test_speed.md")
    for path in scan:
        try:
            lines = path.read_text(encoding="utf-8").splitlines()
        except (OSError, UnicodeDecodeError):
            continue
        for number, line in enumerate(lines, 1):
            if stale_claim(line):
                failures.append(f"{path.relative_to(root)}:{number} says the pictures suite holds the corpus: {line.strip()}")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print("PASS: control-texts places=4 whole_corpus_command=suites-record")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
