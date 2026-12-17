#!/usr/bin/env python3
"""Machine-wide admission of test work (docs/notes/test_speed.md, "Scheduler").

Every checkout of the repository shares one pool: a CPU count and a memory budget,
held in a small state file in the repository's own directory tree (the git common
directory, `<repo>/.git/ristar-slots/`, which every worktree of the repository
shares).  A job takes `cpu` slots and `mem_mb` of the budget while it runs; a job
larger than the whole budget runs only when the pool is empty.  Waiters are served
in arrival order, except that a waiter that fits may start ahead of its turn while
every waiter before it has waited less than BACKFILL_SECONDS: slots do not stand
idle behind a large job, and a large job waits at most that much longer before the
pool drains for it, so it is never starved by a stream of small ones.  A
holder that died without releasing (killed, machine-wide OOM) is noticed by its
pid and start time and its share returned.

    RISTAR_SLOT_POOL=DIR        the pool directory (`dev` sets it; unset = no pool)
    RISTAR_POOL_CPUS=N          slots (default 10 of the machine's 12 threads)
    RISTAR_MEM_BUDGET_MB=MB     memory budget (default 6144)

    python3 tools/slot_pool.py hold CPU MEM_MB LABEL -- COMMAND...   run COMMAND holding a share
    python3 tools/slot_pool.py show                                  print the holders and waiters
"""

import fcntl
import functools
import itertools
import os
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

DEFAULT_CPUS = 10
DEFAULT_BUDGET_MB = 6144
POLL_SECONDS = 0.2
BACKFILL_SECONDS = 5.0
MEMORY_HOOK_ENV = "RISTAR_POOL_MEMORY_MB_FILE"
WAIT_HOOK_ENV = "RISTAR_POOL_WAIT_SECONDS"
_tickets = itertools.count(1)
_ticket_lock = threading.Lock()


def _start_time(pid):
    try:
        return Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[19]
    except (OSError, IndexError):
        return None


def _holder_ancestor(owners):
    """The token of a holder whose strict child tree this process is in, or None.
    The holder process itself is excluded, so its own new independent work still
    respects the queue and the backfill bound."""
    if not owners:
        return None
    try:
        current = Path(f"/proc/{os.getpid()}/stat").read_text().rsplit(")", 1)[1].split()
        pid = int(current[1])
    except (OSError, IndexError, ValueError):
        return None
    seen = set()
    while pid and pid not in seen:
        seen.add(pid)
        try:
            stat = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
            start = stat[19]
            parent = int(stat[1])
        except (OSError, IndexError, ValueError):
            return None
        token = f"{pid}:{start}"
        if token in owners:
            return token
        pid = parent
    return None


class Pool:
    def __init__(self, directory, cpus=None, budget_mb=None, backfill_seconds=BACKFILL_SECONDS):
        self.backfill_seconds = backfill_seconds
        self.dir = Path(directory)
        self.dir.mkdir(parents=True, exist_ok=True)
        self.cpus = cpus or int(os.environ.get("RISTAR_POOL_CPUS") or DEFAULT_CPUS)
        self.budget_mb = budget_mb or int(os.environ.get("RISTAR_MEM_BUDGET_MB") or DEFAULT_BUDGET_MB)
        self.lock_path = self.dir / "pool.lock"
        self.state_path = self.dir / "pool.state"
        self.me = f"{os.getpid()}:{_start_time(os.getpid())}"

    def _read(self):
        rows = []
        try:
            text = self.state_path.read_text()
        except FileNotFoundError:
            return rows
        for line in text.splitlines():
            fields = line.split(" ", 6)
            if len(fields) != 7:
                continue
            kind, ticket, owner, cpu, mem, arrival, label = fields
            pid, _, start = owner.partition(":")
            if _start_time(int(pid)) != start:
                continue
            rows.append([kind, ticket, owner, float(cpu), int(mem), float(arrival), label])
        return rows

    def _write(self, rows):
        tmp = self.state_path.with_suffix(f".tmp{os.getpid()}.{threading.get_ident()}")
        tmp.write_text("".join(f"{r[0]} {r[1]} {r[2]} {r[3]:g} {r[4]} {r[5]:.3f} {r[6]}\n" for r in rows))
        os.replace(tmp, self.state_path)

    def _locked(self, update):
        with open(self.lock_path, "a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            try:
                rows = self._read()
                before = [list(row) for row in rows]
                result = update(rows)
                if rows != before or self._has_dead_rows(len(rows)):
                    self._write(rows)
                return result
            finally:
                fcntl.flock(lock, fcntl.LOCK_UN)

    def _has_dead_rows(self, live):
        try:
            return sum(1 for line in self.state_path.read_text().splitlines() if line.strip()) != live
        except FileNotFoundError:
            return False

    def acquire(self, cpu, mem_mb, label="job", cancel=None):
        """Waits for a share and returns its ticket; returns None instead when
        cancel() returns true while waiting (the caller found room elsewhere)."""
        with _ticket_lock:
            ticket = f"{self.me}/{next(_tickets)}"
        label = label.replace("\n", " ")[:80] or "job"

        def enqueue(rows):
            rows.append(["wait", ticket, self.me, cpu, mem_mb, time.time(), label])

        def try_take(rows):
            held = [r for r in rows if r[0] == "hold"]
            waiting = sorted((r for r in rows if r[0] == "wait"), key=lambda r: (r[5], r[1]))
            mine = next((r for r in rows if r[1] == ticket), None)
            if mine is None:
                rows.append(["wait", ticket, self.me, cpu, mem_mb, time.time(), label])
                return False
            used_cpu = sum(r[3] for r in held)
            used_mem = sum(r[4] for r in held)
            ahead = [r for r in waiting if (r[5], r[1]) < (mine[5], mine[1])]
            if not held and not ahead:
                mine[0] = "hold"
                return True
            fits = used_cpu + cpu <= self.cpus and used_mem + mem_mb <= self.budget_mb
            if fits and _holder_ancestor({r[2] for r in held}) is not None:
                # A descendant of a holder must not deadlock behind a waiter that can
                # only fit once the holder releases.
                mine[0] = "hold"
                return True
            now = time.time()
            if not fits or any(now - r[5] >= self.backfill_seconds for r in ahead):
                return False
            mine[0] = "hold"
            return True

        def withdraw(rows):
            rows[:] = [r for r in rows if r[1] != ticket]

        self._locked(enqueue)
        while not self._locked(try_take):
            if cancel is not None and cancel():
                self._locked(withdraw)
                return None
            time.sleep(POLL_SECONDS)
        return ticket

    def release(self, ticket):
        def drop(rows):
            rows[:] = [r for r in rows if r[1] != ticket]
        self._locked(drop)

    def show(self):
        rows = self._locked(lambda rows: list(rows))
        held = [r for r in rows if r[0] == "hold"]
        print(f"pool {self.dir}: cpus {sum(r[3] for r in held):g}/{self.cpus} "
              f"memory {sum(r[4] for r in held)}/{self.budget_mb} MB")
        for r in sorted(rows, key=lambda r: r[5]):
            print(f"  {r[0]} cpu={r[3]:g} mem={r[4]}MB pid={r[2].split(':')[0]} {r[6]}")


def pool_from_env():
    directory = os.environ.get("RISTAR_SLOT_POOL")
    return Pool(directory) if directory else None


@functools.lru_cache(maxsize=1)
def shared_pool_dir():
    root = Path(__file__).resolve().parent.parent
    try:
        result = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "--path-format=absolute", "--git-common-dir"],
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, timeout=5)
        if result.returncode == 0 and result.stdout.strip():
            return Path(result.stdout.strip()) / "ristar-slots"
    except (OSError, subprocess.SubprocessError):
        pass
    return root / "build" / ".slots"


def private_pool_hook_allowed():
    directory = os.environ.get("RISTAR_SLOT_POOL")
    if not directory:
        return False
    return os.path.realpath(directory) != os.path.realpath(shared_pool_dir())


def hook_memory_mb():
    if not private_pool_hook_allowed():
        return None
    path = os.environ.get(MEMORY_HOOK_ENV)
    if not path:
        return None
    try:
        return int(Path(path).read_text(encoding="utf-8").strip())
    except (OSError, ValueError):
        return None


def available_mb():
    hooked = hook_memory_mb()
    if hooked is not None:
        return hooked
    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return 0


def wait_poll_seconds():
    if private_pool_hook_allowed():
        raw = os.environ.get(WAIT_HOOK_ENV)
        if raw:
            try:
                value = float(raw)
            except ValueError:
                value = 0
            if value > 0:
                return value
    return 20


def own_ticket_share(pool):
    """The CPU and memory share an outer holder has already taken for this command;
    exclusive asks for the rest so the parent's share plus ours is the whole pool."""
    if not os.environ.get("RISTAR_POOL_INHERITED"):
        return 0.0, 0
    cpu = float(os.environ.get("RISTAR_POOL_INHERITED_CPU") or os.environ["RISTAR_POOL_INHERITED"])
    mem = int(os.environ["RISTAR_POOL_INHERITED_MEM"]) if os.environ.get("RISTAR_POOL_INHERITED_MEM") else 0
    return min(cpu, float(pool.cpus)), min(mem, pool.budget_mb)


def exclusive(label, command):
    threshold_mb = 3000
    if os.environ.get("RISTAR_POOL_INHERITED"):
        print(f"display lock: {label}: inherited pool share; run ./dev <target> instead of nesting an exclusive check under a hold or --heavy",
              flush=True)

    poll_seconds = wait_poll_seconds()

    def wait_for_memory():
        avail = available_mb()
        while avail < threshold_mb:
            print(f"display lock: {label}: MemAvailable={avail} MB below {threshold_mb} MB; waiting",
                  flush=True)
            time.sleep(poll_seconds)
            avail = available_mb()
        return avail

    wait_for_memory()
    pool = pool_from_env()
    ticket = None
    if pool:
        held_cpu, held_mem = own_ticket_share(pool)
        want_cpu = max(0.0, pool.cpus - held_cpu)
        want_mem = max(0, pool.budget_mb - held_mem) if os.environ.get("RISTAR_POOL_INHERITED_MEM") \
            or not os.environ.get("RISTAR_POOL_INHERITED") else 0
        ticket = pool.acquire(want_cpu, want_mem, label)
    env = dict(os.environ, RISTAR_POOL_INHERITED=str(pool.cpus),
               RISTAR_POOL_INHERITED_CPU=str(pool.cpus),
               RISTAR_POOL_INHERITED_MEM=str(pool.budget_mb)) if pool else None
    child = None
    try:
        avail = wait_for_memory()
        load = Path("/proc/loadavg").read_text().split()[0]
        print(f"display lock: {label}: MemAvailable={avail} MB load={load}; running", flush=True)
        child = subprocess.Popen(command, env=env, start_new_session=True)

        def stop_child(signum):
            try:
                os.killpg(child.pid, signum)
            except ProcessLookupError:
                return
            if signum != signal.SIGKILL:
                try:
                    child.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    try:
                        os.killpg(child.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass

        def forward(signum, frame):
            stop_child(signum)
            raise SystemExit(128 + signum)

        previous = {}
        for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP, signal.SIGQUIT):
            previous[signum] = signal.signal(signum, forward)
        try:
            return child.wait()
        finally:
            for signum, handler in previous.items():
                signal.signal(signum, handler)
            if child.poll() is None:
                stop_child(signal.SIGTERM)
    finally:
        if ticket:
            pool.release(ticket)


def main(argv):
    if argv[:1] == ["show"]:
        pool = pool_from_env()
        if pool is None:
            print("RISTAR_SLOT_POOL is not set")
            return 2
        pool.show()
        return 0
    if len(argv) >= 4 and argv[0] == "exclusive" and argv[2] == "--":
        return exclusive(argv[1], argv[3:])
    if len(argv) >= 5 and argv[0] == "hold" and argv[4] == "--":
        cpu, mem_mb, label, command = float(argv[1]), int(argv[2]), argv[3], argv[5:]
        pool = pool_from_env()
        ticket = pool.acquire(cpu, mem_mb, label) if pool else None
        if pool:
            outer_cpu = float(os.environ.get("RISTAR_POOL_INHERITED_CPU") or 0)
            outer_mem = int(os.environ.get("RISTAR_POOL_INHERITED_MEM") or 0)
            env = dict(os.environ, RISTAR_POOL_INHERITED=str(int(cpu)),
                       RISTAR_POOL_INHERITED_CPU=str(outer_cpu + cpu),
                       RISTAR_POOL_INHERITED_MEM=str(outer_mem + mem_mb))
        else:
            env = None
        try:
            return subprocess.call(command, env=env)
        finally:
            if ticket:
                pool.release(ticket)
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
