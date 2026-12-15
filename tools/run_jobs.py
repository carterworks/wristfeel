#!/usr/bin/env python3
"""Run independent jobs in parallel and report them in a fixed order.

    python3 tools/run_jobs.py [--parallel N] [--mem-budget MB] --log-dir DIR JOBFILE

JOBFILE has one job per line, `NAME WEIGHT_MB COST -- SHELL COMMAND`; blank lines
and lines starting with `#` are skipped.  NAME must be unique and is the log's
file name; WEIGHT_MB is the job's peak memory; COST is any number that orders the
start (largest first, so the longest job does not start last).  Each command runs
under `bash -c` with its stdout and stderr in DIR/NAME.log.  When a job ends and
every job listed before it has been reported, its log is copied to stdout, so the
output is the same byte for byte whatever the parallelism.  A failed job adds the
line `run_jobs: FAILED NAME exit=N log=PATH`; the exit status is 1 if any failed.

Parallelism: --parallel, else RISTAR_JOBS, else min(8, cpus - 4); SERIAL=1 forces
one.  A job starts only while the running jobs' weights plus its own fit the
budget (--mem-budget, else RISTAR_MEM_BUDGET_MB, else 6144), or when nothing runs.
Callers in Python use `Slots` and `run_jobs` directly (docs/notes/test_speed.md).
"""

import argparse
import os
import shutil
import sys
import threading
import time
from dataclasses import dataclass, field
from pathlib import Path

DEFAULT_BUDGET_MB = 6144
BASH = shutil.which("bash") or "/bin/sh"


def default_parallel():
    if os.environ.get("SERIAL") == "1":
        return 1
    value = os.environ.get("RISTAR_JOBS")
    if value:
        return max(1, int(value))
    return max(1, min(8, (os.cpu_count() or 2) - 4))


def default_budget_mb():
    value = os.environ.get("RISTAR_MEM_BUDGET_MB")
    return int(value) if value else DEFAULT_BUDGET_MB


class Slots:
    """Admits work while both the count and the summed weight fit; among waiters
    the highest priority goes first (ties in arrival order)."""

    def __init__(self, parallel=None, budget_mb=None):
        self.parallel = parallel or default_parallel()
        self.budget_mb = budget_mb or default_budget_mb()
        self.running = 0
        self.weight = 0
        self.waiting = []
        self.arrivals = 0
        self.cond = threading.Condition()

    def fits(self, weight_mb):
        if self.running == 0:
            return True
        return self.running < self.parallel and self.weight + weight_mb <= self.budget_mb

    def acquire(self, weight_mb=0, priority=0):
        with self.cond:
            self.arrivals += 1
            ticket = (-priority, self.arrivals)
            self.waiting.append(ticket)
            while min(self.waiting) != ticket or not self.fits(weight_mb):
                self.cond.wait()
            self.waiting.remove(ticket)
            self.running += 1
            self.weight += weight_mb
            self.cond.notify_all()

    def release(self, weight_mb=0):
        with self.cond:
            self.running -= 1
            self.weight -= weight_mb
            self.cond.notify_all()

    def hold(self, weight_mb=0, priority=0):
        return _Held(self, weight_mb, priority)


class _Held:
    def __init__(self, slots, weight_mb, priority):
        self.slots, self.weight_mb, self.priority = slots, weight_mb, priority

    def __enter__(self):
        self.slots.acquire(self.weight_mb, self.priority)
        return self

    def __exit__(self, *exc):
        self.slots.release(self.weight_mb)
        return False


@dataclass
class Job:
    name: str
    command: str
    weight_mb: int = 100
    cost: float = 1.0
    returncode: int = None
    seconds: float = 0.0
    cpu_seconds: float = 0.0
    max_rss_mb: int = 0
    log: Path = None
    done: threading.Event = field(default_factory=threading.Event)


def run_one(job, env=None):
    job.log.parent.mkdir(parents=True, exist_ok=True)
    start = time.monotonic()
    with open(job.log, "wb") as log:
        pid = os.posix_spawn(BASH, ["bash", "-c", job.command],
                             os.environ if env is None else env,
                             file_actions=[(os.POSIX_SPAWN_DUP2, log.fileno(), 1),
                                           (os.POSIX_SPAWN_DUP2, log.fileno(), 2),
                                           (os.POSIX_SPAWN_OPEN, 0, "/dev/null", os.O_RDONLY, 0)])
        _, status, usage = os.wait4(pid, 0)
    job.seconds = time.monotonic() - start
    job.cpu_seconds = usage.ru_utime + usage.ru_stime
    job.max_rss_mb = usage.ru_maxrss // 1024
    job.returncode = os.waitstatus_to_exitcode(status)


def run_jobs(jobs, log_dir, slots=None, out=None, timings=None):
    """Runs every job, prints each log in list order, returns the failed jobs."""
    slots = slots or Slots()
    out = out or sys.stdout
    names = [job.name for job in jobs]
    if len(set(names)) != len(names):
        raise SystemExit("run_jobs: duplicate job names")
    for job in jobs:
        job.log = Path(log_dir) / f"{job.name}.log"
    order = sorted(range(len(jobs)), key=lambda i: -jobs[i].cost)

    def worker(job):
        try:
            run_one(job)
        except OSError as error:
            job.returncode = 127
            job.log.write_text(f"run_jobs: cannot start: {error}\n")
        finally:
            slots.release(job.weight_mb)
            job.done.set()

    def starter():
        for index in order:
            job = jobs[index]
            slots.acquire(job.weight_mb, job.cost)
            threading.Thread(target=worker, args=(job,), daemon=True).start()

    threading.Thread(target=starter, daemon=True).start()
    failed = []
    for job in jobs:
        job.done.wait()
        out.write(job.log.read_text(errors="replace"))
        if job.returncode != 0:
            failed.append(job)
            out.write(f"run_jobs: FAILED {job.name} exit={job.returncode} log={job.log}\n")
        out.flush()
    if timings:
        Path(timings).parent.mkdir(parents=True, exist_ok=True)
        with open(timings, "w", encoding="utf-8") as table:
            table.write("# name exit seconds cpu_seconds max_rss_mb\n")
            for job in jobs:
                table.write(f"{job.name} {job.returncode} {job.seconds:.1f} "
                            f"{job.cpu_seconds:.1f} {job.max_rss_mb}\n")
    return failed


def parse_job_file(path):
    jobs = []
    for number, line in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        head, sep, command = line.partition(" -- ")
        fields = head.split()
        if not sep or len(fields) != 3 or not command.strip():
            raise SystemExit(f"run_jobs: {path}:{number}: want NAME WEIGHT_MB COST -- COMMAND")
        name, weight, cost = fields
        if "/" in name:
            raise SystemExit(f"run_jobs: {path}:{number}: a name may not contain /")
        jobs.append(Job(name, command, int(weight), float(cost)))
    return jobs


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--parallel", type=int)
    parser.add_argument("--mem-budget", type=int, metavar="MB")
    parser.add_argument("--log-dir", required=True)
    parser.add_argument("--timings", help="write each job's exit, seconds, CPU seconds and peak RSS here")
    parser.add_argument("jobfile")
    args = parser.parse_args(argv)
    jobs = parse_job_file(args.jobfile)
    if not jobs:
        print("run_jobs: FAILED no jobs")
        return 1
    parallel = 1 if os.environ.get("SERIAL") == "1" else args.parallel
    failed = run_jobs(jobs, args.log_dir, Slots(parallel, args.mem_budget), timings=args.timings)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
