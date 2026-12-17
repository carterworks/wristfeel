#!/usr/bin/env python3
"""Run independent jobs in parallel and report them in a fixed order.

    python3 tools/run_jobs.py [--parallel N] [--mem-budget MB] [--timings FILE]
                              [--scratch DIR] [--label PREFIX] --log-dir DIR JOBFILE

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
With RISTAR_SLOT_POOL set (`./dev` sets it) every job also holds one slot of the
machine-wide pool (tools/slot_pool.py).  Every job sees $JOB_NAME, and with
--scratch an empty private directory $JOB_SCRATCH (= SCRATCH/NAME).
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

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from slot_pool import pool_from_env  # noqa: E402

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
    the highest priority goes first (ties in arrival order).

    With a machine-wide pool (RISTAR_SLOT_POOL, tools/slot_pool.py) each admitted
    unit of work also takes one CPU slot and its weight from the pool, except the
    slots this process inherited from the job that started it
    (RISTAR_POOL_INHERITED): a check that holds one pool slot can always run one
    of its own jobs in it, so nested runners never wait on each other."""

    def __init__(self, parallel=None, budget_mb=None, pool=None):
        self.parallel = parallel or default_parallel()
        self.budget_mb = budget_mb or default_budget_mb()
        self.pool = pool if pool is not None else pool_from_env()
        self.inherited = int(os.environ.get("RISTAR_POOL_INHERITED") or 0) if self.pool else 0
        self.running = 0
        self.weight = 0
        self.waiting = []
        self.arrivals = 0
        self.cond = threading.Condition()

    def fits(self, weight_mb):
        if self.running == 0:
            return True
        return self.running < self.parallel and self.weight + weight_mb <= self.budget_mb

    def acquire(self, weight_mb=0, priority=0, label="job", cpu=1):
        """Waits for room; returns the token release() wants."""
        with self.cond:
            self.arrivals += 1
            ticket = (-priority, self.arrivals)
            self.waiting.append(ticket)
            while min(self.waiting) != ticket or not self.fits(weight_mb):
                self.cond.wait()
            self.waiting.remove(ticket)
            self.running += 1
            self.weight += weight_mb
            inherited = self.inherited > 0
            if inherited:
                self.inherited -= 1
            self.cond.notify_all()
        if inherited:
            return ("inherited", None)
        if self.pool:
            # The inherited slot is freed by our own jobs while this one may still be
            # queued machine-wide; it takes that slot then rather than leave it idle.
            take = self._take_inherited if cpu <= 1 else None
            ticket = self.pool.acquire(cpu, weight_mb, label, cancel=take)
            return ("inherited", None) if ticket is None else ("pool", ticket)
        return ("local", None)

    def _take_inherited(self):
        with self.cond:
            if self.inherited > 0:
                self.inherited -= 1
                return True
            return False

    def release(self, weight_mb=0, token=None):
        kind, ticket = token or ("local", None)
        if kind == "pool":
            self.pool.release(ticket)
        with self.cond:
            if kind == "inherited":
                self.inherited += 1
            self.running -= 1
            self.weight -= weight_mb
            self.cond.notify_all()

    def child_env(self, token, env=None):
        """The environment for a command run under token: it holds one pool slot."""
        env = dict(os.environ if env is None else env)
        if self.pool:
            env["RISTAR_POOL_INHERITED"] = "1"
        return env

    def hold(self, weight_mb=0, priority=0, label="job", cpu=1):
        return _Held(self, weight_mb, priority, label, cpu)


class _Held:
    def __init__(self, slots, weight_mb, priority, label, cpu=1):
        self.slots, self.weight_mb, self.priority, self.label = slots, weight_mb, priority, label
        self.cpu = cpu
        self.token = None

    def __enter__(self):
        self.token = self.slots.acquire(self.weight_mb, self.priority, self.label, self.cpu)
        return self

    def __exit__(self, *exc):
        self.slots.release(self.weight_mb, self.token)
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
    scratch: Path = None
    done: threading.Event = field(default_factory=threading.Event)


def run_one(job, env=None):
    job.log.parent.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ if env is None else env, JOB_NAME=job.name)
    if job.scratch:
        shutil.rmtree(job.scratch, ignore_errors=True)
        job.scratch.mkdir(parents=True)
        env["JOB_SCRATCH"] = str(job.scratch)
    start = time.monotonic()
    with open(job.log, "wb") as log:
        pid = os.posix_spawn(BASH, ["bash", "-c", job.command], env,
                             file_actions=[(os.POSIX_SPAWN_DUP2, log.fileno(), 1),
                                           (os.POSIX_SPAWN_DUP2, log.fileno(), 2),
                                           (os.POSIX_SPAWN_OPEN, 0, "/dev/null", os.O_RDONLY, 0)])
        _, status, usage = os.wait4(pid, 0)
    job.seconds = time.monotonic() - start
    job.cpu_seconds = usage.ru_utime + usage.ru_stime
    job.max_rss_mb = usage.ru_maxrss // 1024
    job.returncode = os.waitstatus_to_exitcode(status)


def run_jobs(jobs, log_dir, slots=None, out=None, timings=None, scratch_dir=None, label=""):
    """Runs every job, prints each log in list order, returns the failed jobs.

    With scratch_dir each job gets an empty directory scratch_dir/NAME, named by
    $JOB_SCRATCH in its environment; $JOB_NAME is always set."""
    slots = slots or Slots()
    out = out or sys.stdout
    names = [job.name for job in jobs]
    if len(set(names)) != len(names):
        raise SystemExit("run_jobs: duplicate job names")
    for job in jobs:
        job.log = Path(log_dir) / f"{job.name}.log"
        if scratch_dir:
            job.scratch = Path(scratch_dir) / job.name
    order = sorted(range(len(jobs)), key=lambda i: -jobs[i].cost)

    def worker(job, token):
        try:
            run_one(job, slots.child_env(token))
        except OSError as error:
            job.returncode = 127
            job.log.write_text(f"run_jobs: cannot start: {error}\n")
        finally:
            slots.release(job.weight_mb, token)
            job.done.set()

    def starter():
        for index in order:
            job = jobs[index]
            token = slots.acquire(job.weight_mb, job.cost, f"{label}{job.name}")
            threading.Thread(target=worker, args=(job, token), daemon=True).start()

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
    parser.add_argument("--scratch", help="give each job an empty directory SCRATCH/NAME as $JOB_SCRATCH")
    parser.add_argument("--label", default="", help="prefix of the jobs' names in the machine-wide pool")
    parser.add_argument("jobfile")
    args = parser.parse_args(argv)
    jobs = parse_job_file(args.jobfile)
    if not jobs:
        print("run_jobs: FAILED no jobs")
        return 1
    parallel = 1 if os.environ.get("SERIAL") == "1" else args.parallel
    failed = run_jobs(jobs, args.log_dir, Slots(parallel, args.mem_budget), timings=args.timings,
                      scratch_dir=args.scratch, label=args.label)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
