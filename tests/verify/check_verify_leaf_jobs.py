#!/usr/bin/env python3
"""check-verify-leaf through the parallel runner: the same checks, one job each.

    python3 tests/verify/check_verify_leaf_jobs.py [--area cases|mutants] [--only NAME,...]

`tools/verify_leaf.py check --only NAME` runs exactly one of the checker's
independent parts: a named self-check (game-flags, hidden-seed, ...) or one
accepted, mutant, seed-fixture or open case.  This wrapper runs every part as its own job
(tools/run_jobs.py), prints each part's lines in the checker's own order, and ends
with the checker's summary line, counted over all parts.  Neighbouring cheap parts
share one job (`--only a,b,c`), because each checker process spends about 3 CPU
seconds starting; the slow self-checks get a job each.  The verifier is not
changed: its parts already write under per-label directories.

The parts come from `verify_leaf.py check --list` (lines `KIND NAME`, KIND one of
self, accepted, mutants, seed, open) when the checker offers it, else
from the case directories under tests/verify_leaf/ and the `"<name>" in only`
blocks of verify_leaf.py's check().

`--area` runs one half, so each fits its suite's 300 s budget (AGENTS rule 17):
`cases` (check-verify-leaf-cases, suite decomp) is the accepted, seed-fixture
and open cases and the self-checks that are not controls; `mutants`
(check-verify-leaf-mutants, suite decomp-verifier) is the mutants and the
`*-control` self-checks.  The last line names the half.
"""

import argparse
import io
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from run_jobs import Job, Slots, run_jobs  # noqa: E402

VERIFY_LEAF = ROOT / "tools" / "verify_leaf.py"
CASES = ROOT / "tests" / "verify_leaf"
WEIGHT_MB = 200
KINDS = ("self", "accepted", "mutants", "seed", "open")
SUMMARY = re.compile(r"^(PASS|FAIL): check-verify-leaf\b")
SLOW_PARTS = {"hidden-seed": 50, "names-identity": 20, "readability-debt": 20}
BATCHES = 32
AREAS = {"cases": ("accepted", "seed", "open"), "mutants": ("mutants",)}


def in_area(part, area):
    name, kind = part
    if area is None:
        return True
    if kind == "self":
        return (area == "mutants") == name.endswith("-control")
    return kind in AREAS[area]


def listed_parts():
    result = subprocess.run([sys.executable, str(VERIFY_LEAF), "check", "--list"], cwd=ROOT,
                            capture_output=True, text=True)
    if result.returncode != 0:
        return None
    parts = [line.split() for line in result.stdout.splitlines() if line.strip()]
    if any(len(fields) != 2 or fields[0] not in KINDS for fields in parts):
        raise SystemExit("verify_leaf.py check --list: want lines 'KIND NAME', KIND one of %s"
                         % " ".join(KINDS))
    return [(name, kind) for kind, name in parts] or None


def discovered_parts():
    source = VERIFY_LEAF.read_text(encoding="utf-8")
    body = source[source.index("\ndef check(args)"):]
    body = body[:body.index("\ndef ", 1)]
    parts = []
    for name in re.findall(r'"([A-Za-z0-9_-]+)" in only', body):
        if (name, "self") not in parts:
            parts.append((name, "self"))
    for kind in ("accepted", "mutants", "open"):
        directory = CASES / kind
        parts += [(path.name, kind) for path in sorted(directory.iterdir()) if path.is_dir()]
    return parts


class Summary:
    """Counts the per-part lines exactly as check() counts them."""

    def __init__(self, name="check-verify-leaf"):
        self.name = name
        self.accepted = self.readability_debt = self.rejected = self.still_open = 0
        self.ran_accepted = self.ran_mutants = self.ran_seed = 0
        self.seed_found = 0
        self.open_seed = []
        self.cases = 0
        self.failing = []

    def add(self, batch, text, exit_code):
        """batch: [(name, kind)] run by one checker process."""
        for _, kind in batch:
            if kind == "accepted":
                self.ran_accepted += 1
            if kind == "mutants":
                self.ran_mutants += 1
            if kind == "seed":
                self.ran_seed += 1
        accepted_names = {name for name, kind in batch if kind == "accepted"}
        self_patterns = [re.compile(r"^(?:not )?ok %s(?:[ :]|$)" % re.escape(name))
                         for name, kind in batch if kind == "self"]
        summary = None
        for line in text.splitlines():
            if SUMMARY.match(line):
                summary = line
            elif line.startswith("ok accepted "):
                self.accepted += 1
                self.cases += 1
            elif line.startswith("ok readability-debt ") and \
                    line.split()[2] in accepted_names:
                self.readability_debt += 1
                self.cases += 1
            elif line.startswith("ok seed fixture "):
                self.seed_found += 1
                self.cases += 1
            elif line.startswith("open seed fixture "):
                self.open_seed.append(line.split()[3].rstrip(":"))
                self.cases += 1
            elif line.startswith("not ok accepted "):
                self.cases += 1
            elif line.startswith("ok rejected "):
                self.rejected += 1
                self.cases += 1
            elif line.startswith("not ok rejected "):
                self.cases += 1
            elif line.startswith("open attack "):
                self.cases += 1
                if " still accepted " in line:
                    self.still_open += 1
            elif any(pattern.match(line) for pattern in self_patterns):
                self.cases += 1
        names = [name for name, _ in batch]
        if summary is None:
            self.failing += names
            return
        match = re.search(r"failing=(\S+)", summary)
        if match:
            self.failing += [item for item in match.group(1).split(",") if item]
        elif summary.startswith("FAIL") or exit_code != 0:
            self.failing += names

    def mismatches(self, parts):
        problems = []
        if self.cases != parts:
            problems.append(f"cases={self.cases}!=parts={parts}")
        if self.accepted + self.readability_debt != self.ran_accepted:
            problems.append(f"accepted={self.accepted}+readability_debt={self.readability_debt}"
                            f"!=ran_accepted={self.ran_accepted}")
        if self.seed_found + len(self.open_seed) != self.ran_seed:
            problems.append(f"seed_fixtures={self.seed_found}+{len(self.open_seed)}"
                            f"!=ran_seed={self.ran_seed}")
        if self.rejected != self.ran_mutants:
            problems.append(f"rejected={self.rejected}!=ran_mutants={self.ran_mutants}")
        return problems

    def line(self, parts):
        mismatches = self.mismatches(parts)
        open_attacks = self.still_open + len(self.open_seed)
        seed = "seed_fixtures_found=%d/%d open_seed=%s" % (
            self.seed_found, self.ran_seed, ",".join(self.open_seed) or "-")
        if self.failing or mismatches:
            line = ("FAIL: %s accepted=%d/%d readability_debt=%d "
                    "mutants_rejected=%d/%d open_attacks=%d %s failing=%s parts=%d cases=%d"
                    % (self.name, self.accepted, self.ran_accepted, self.readability_debt, self.rejected,
                       self.ran_mutants, open_attacks, seed, ",".join(self.failing) or "none",
                       parts, self.cases))
            if mismatches:
                line += " mismatch=" + ";".join(mismatches)
            return line
        return ("PASS: %s accepted=%d readability_debt=%d mutants_rejected=%d/%d "
                "open_attacks=%d %s parts=%d cases=%d"
                % (self.name, self.accepted, self.readability_debt, self.rejected, self.ran_mutants,
                   open_attacks, seed, parts, self.cases))


def cost(name):
    return SLOW_PARTS.get(name, 3)


def contiguous_batches(parts):
    """Runs of neighbouring parts, so the output keeps the checker's order; a slow
    part is a batch of its own."""
    target = max(sum(cost(name) for name, _ in parts) / BATCHES, 1)
    batches, current, weight = [], [], 0
    for part in parts:
        if current and (weight + cost(part[0]) > target or part[0] in SLOW_PARTS
                        or current[-1][0] in SLOW_PARTS):
            batches.append(current)
            current, weight = [], 0
        current.append(part)
        weight += cost(part[0])
    if current:
        batches.append(current)
    return batches


class WithoutSummaries(io.TextIOBase):
    def __init__(self, out):
        self.out = out

    def write(self, text):
        kept = [line for line in text.splitlines(keepends=True) if not SUMMARY.match(line)]
        self.out.write("".join(kept))
        return len(text)

    def flush(self):
        self.out.flush()


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--only", default="")
    parser.add_argument("--area", choices=sorted(AREAS))
    args = parser.parse_args(argv)
    label = "check-verify-leaf" + ("-" + args.area if args.area else "")
    all_parts = [part for part in listed_parts() or discovered_parts()
                 if in_area(part, args.area)]
    only = {name for name in args.only.split(",") if name}
    unknown = sorted(name for name in only if not any(part[0] == name for part in all_parts))
    if unknown:
        print("FAIL: %s checked nothing (parts=0 cases=0) "
              "ONLY=%s matches no part" % (label, ",".join(unknown)))
        return 1
    parts = [part for part in all_parts if not only or part[0] in only]
    if not parts:
        print("FAIL: %s checked nothing (parts=0 cases=0)" % label)
        return 1
    work = ROOT / "build" / label
    batches = contiguous_batches(parts)
    jobs = [Job("%03d-%s" % (index, batch[0][0]),
                "exec %s %s check --only %s" % (sys.executable, VERIFY_LEAF,
                                                ",".join(name for name, _ in batch)),
                WEIGHT_MB, sum(cost(name) for name, _ in batch))
            for index, batch in enumerate(batches)]
    run_jobs(jobs, work / "logs", Slots(parallel=8), out=WithoutSummaries(sys.stdout),
             timings=work / "timings.txt", label="verify-leaf:")
    summary = Summary(label)
    for job, batch in zip(jobs, batches):
        if not job.log.is_file():
            summary.failing += [name for name, _ in batch]
            continue
        summary.add(batch, job.log.read_text(errors="replace"), job.returncode)
    if summary.cases == 0:
        print("FAIL: %s checked nothing (parts=%d cases=0)" % (label, len(parts)))
        return 1
    print(summary.line(len(parts)))
    return 1 if summary.failing or summary.mismatches(len(parts)) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
