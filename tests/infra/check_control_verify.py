#!/usr/bin/env python3
"""Control for the check-verify-leaf job wrapper: missing counts and a missing job
log each end in a FAIL: last line with no traceback; matching counts pass."""

import argparse
import os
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
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-verify"
    shutil.rmtree(work, ignore_errors=True)
    sb = work / "sandbox"
    (sb / "tests" / "verify").mkdir(parents=True)
    (sb / "tools").mkdir(parents=True)
    shutil.copy2(root / "tests" / "verify" / "check_verify_leaf_jobs.py",
                 sb / "tests" / "verify" / "check_verify_leaf_jobs.py")
    (sb / "tools" / "verify_leaf.py").write_text(
        "import sys\n"
        "if __name__ == '__main__':\n"
        "    sys.exit(2)\n\n"
        "def check(args):\n"
        "    if not only or \"self1\" in only:\n"
        "        pass\n\n"
        "def other():\n"
        "    pass\n")
    (sb / "tools" / "run_jobs.py").write_text('''import os
from pathlib import Path


class Slots:
    def __init__(self, parallel=4, pool=False):
        self.parallel = parallel


class Job:
    def __init__(self, name, command, weight_mb, cost):
        self.name = name
        self.command = command
        self.weight_mb = weight_mb
        self.cost = cost
        self.log = Path(name)
        self.returncode = 0


def run_jobs(jobs, log_dir, slots, out=None, timings=None, label=""):
    log_dir = Path(log_dir)
    log_dir.mkdir(parents=True, exist_ok=True)
    mode = os.environ.get("FAKE_MODE", "normal")
    for job in jobs:
        job.log = log_dir / f"{job.name}.log"
        names = job.command.split("--only ", 1)[1].split(",")
        if mode == "missing" and job.name.endswith("-acc1"):
            job.log.unlink(missing_ok=True)
            continue
        lines = []
        for name in names:
            if mode == "accepted" and name == "acc1":
                continue
            if mode == "rejected" and name == "mut1":
                continue
            if mode == "self" and name == "self1":
                continue
            if name.startswith("acc"):
                lines.append(f"ok accepted {name}: case")
            elif name.startswith("mut"):
                lines.append(f"ok rejected {name}: case")
            else:
                lines.append(f"ok {name}")
        lines.append("PASS: check-verify-leaf accepted=1 mutants_rejected=1/1 open_attacks=0")
        job.log.write_text("\\n".join(lines) + "\\n")
    return []
''')
    (sb / "tests" / "verify_leaf" / "accepted" / "acc1").mkdir(parents=True)
    (sb / "tests" / "verify_leaf" / "mutants" / "mut1").mkdir(parents=True)
    (sb / "tests" / "verify_leaf" / "open").mkdir(parents=True)
    wrapper = [sys.executable, str(sb / "tests" / "verify" / "check_verify_leaf_jobs.py")]
    failures = []
    expectations = {
        "normal": (0, "PASS: check-verify-leaf"),
        "accepted": (1, "FAIL: check-verify-leaf"),
        "rejected": (1, "FAIL: check-verify-leaf"),
        "self": (1, "FAIL: check-verify-leaf"),
        "missing": (1, "FAIL: check-verify-leaf"),
    }
    for mode, (want_rc, prefix) in expectations.items():
        env = dict(os.environ, FAKE_MODE=mode)
        result = subprocess.run(wrapper, cwd=sb, env=env, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True)
        out = result.stdout.strip()
        last = out.splitlines()[-1] if out else ""
        if "Traceback" in out:
            failures.append(f"mode {mode}: traceback: {out.splitlines()[-1]}")
        if result.returncode != want_rc or not last.startswith(prefix):
            failures.append(f"mode {mode}: rc={result.returncode} want {want_rc}, last='{last}'")
        if mode == "normal" and "parts=3 cases=3" not in last:
            failures.append(f"mode normal: counts wrong: {last}")
        if mode == "self" and "mismatch=cases=2!=parts=3" not in last:
            failures.append(f"mode self: cases mismatch not named: {last}")
        if mode == "accepted" and "accepted=0" not in last:
            failures.append(f"mode accepted: missing accepted count not shown: {last}")
        if mode == "rejected" and "mutants_rejected=0/1" not in last:
            failures.append(f"mode rejected: missing rejected count not shown: {last}")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print("PASS: control-verify counts_mismatch=FAIL missing_log=FAIL normal=PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
