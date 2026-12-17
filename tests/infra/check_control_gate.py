#!/usr/bin/env python3
"""Control for the landing gate rule, the stamp rule heading and the run-of-record
shape being stated in the same words in AGENTS.md, the integrator brief and
docs/notes/test_speed.md."""

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
M5 = ("The whole corpus, every frame of every movie in both configurations "
      "(`./dev suites-record WHOLE_CORPUS=1`), gates every landing: it is part of the entry-condition "
      "run and must be green on the assembled tree before main moves. It may be skipped only when every "
      "path the pass changes is a document (`docs/`, `*.md`) or a test of another component (under "
      "`tests/`, but not `tests/ref_pictures/` and not `tests/infra/`); the landing line then says "
      "`whole_corpus=not_run` in those words. A pass that changes anything under `src/`, `tools/`, `db/`, "
      "`mk/`, `oracle/`, `movies/`, `tests/ref_pictures/`, `tests/infra/` or the build configuration "
      "(`Makefile`, `dev`, `flake.nix`, `flake.lock`) never skips it. `./dev soak` keeps its background "
      "run as well; no acceptance rests on soak.")
GATE = M5 + (" A pass that changes anything under `src/game/hand/` or the hand-comparison tools also "
             "runs `HAND_CORPUS=1`.")
STAMP_RULE = ("A PASS line never comes from work that did not run. The run of record and every landing's "
              "entry run start with no stamps and print the count of checks actually executed next to the "
              "count listed. In the developer's loop `unchanged=` is always printed. A seeded check is never "
              "stamped.")
HEADING = 'section 9, "A PASS line never comes from work that did not run"'
SHAPE = ("PASS: suites-record suites=<n> checks=<n> distinct=<n> executed=<n> listed=<n> budget=300 "
         "over_300=none unchanged=0 whole_corpus=<PASS|not_run> hand_corpus=<PASS|not_run> total_s=<n>")


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    agents = (root / "AGENTS.md").read_text(encoding="utf-8")
    brief = (root / "docs" / "briefs" / "integrator.md").read_text(encoding="utf-8")
    notes = (root / "docs" / "notes" / "test_speed.md").read_text(encoding="utf-8")
    failures = []

    agents_lines = agents.splitlines()
    rule17 = [line for line in agents_lines if line.startswith("17. ")]
    if len(rule17) != 1 or GATE not in rule17[0]:
        failures.append("AGENTS.md rule 17 does not carry the gate rule verbatim")
    if len(rule17) == 1:
        for phrase in ("split by area", "never trimmed"):
            if phrase not in rule17[0]:
                failures.append(f"AGENTS.md rule 17 lacks '{phrase}'")
    if GATE not in brief:
        failures.append("docs/briefs/integrator.md does not carry the gate rule verbatim")
    if GATE not in notes:
        failures.append("docs/notes/test_speed.md does not carry the gate rule verbatim")
    for name, text in (("AGENTS.md", agents), ("docs/briefs/integrator.md", brief)):
        if GATE.split(". ", 1)[0] in text and GATE not in text:
            failures.append(f"{name} has a partial gate rule")
    entry = [line for line in brief.splitlines() if line.startswith("- Entry condition:")]
    if not entry or "./dev suites-record" not in entry[0] or "WHOLE_CORPUS=1" not in entry[0]:
        failures.append("integrator entry condition does not name ./dev suites-record [WHOLE_CORPUS=1]")
    if entry and "every group of `test-pictures`" in entry[0]:
        failures.append("integrator entry condition still names every group of test-pictures")
    test_line = [line for line in agents_lines if line.startswith("- `./dev test`")]
    if not test_line or "under 5 minutes" in test_line[0] or "300 s" not in test_line[0] or \
            "run of record" not in test_line[0]:
        failures.append("AGENTS.md ./dev test line promises under 5 minutes or lacks 300 s/run of record")
    suites = set()
    for line in (root / "tests" / "infra" / "checks.txt").read_text(encoding="utf-8").splitlines():
        text = line.split("#", 1)[0].strip()
        if not text:
            continue
        fields = text.split()
        if len(fields) >= 4 and fields[3] != "-":
            suites.update(fields[3].split(","))
    suites.discard("soak")
    suite_line = [line for line in agents_lines if line.startswith("- `./dev test-<suite>`")]
    if not suite_line:
        failures.append("AGENTS.md has no ./dev test-<suite> line")
    else:
        missing = sorted(name for name in suites if f"`{name}`" not in suite_line[0])
        if missing:
            failures.append(f"AGENTS.md:45 suite list misses: {', '.join(missing)}")
        if "developer's loop" not in suite_line[0] or "300 s" not in suite_line[0]:
            failures.append("AGENTS.md:45 does not describe the developer's loop at 300 s")
    if notes.count(STAMP_RULE) != 1:
        failures.append(f"docs/notes/test_speed.md has the stamp rule {notes.count(STAMP_RULE)} times, want 1")
    for name, text in (("AGENTS.md", agents), ("docs/briefs/integrator.md", brief)):
        if STAMP_RULE in text:
            failures.append(f"{name} restates the stamp rule instead of pointing to the heading")
        if HEADING not in text:
            failures.append(f"{name} does not point to {HEADING}")
    if "## 9. A PASS line never comes from work that did not run" not in notes:
        failures.append("docs/notes/test_speed.md lacks the stamp rule heading")
    if SHAPE not in notes or SHAPE not in brief:
        failures.append("the record PASS shape is not in both docs/notes/test_speed.md and the brief")
    for phrase in ("The record is taken WARM", "Stamps are never used by the record",
                   "state: build=<present|absent> core_measure=<present|absent> capture_cache_entries=<n>",
                   "split by area", "never trimmed"):
        if phrase not in notes:
            failures.append(f"docs/notes/test_speed.md lacks '{phrase}'")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(f"PASS: control-gate files=3 gate_rule=1 stamp_rule=1 suites={len(suites)} shape=1")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
