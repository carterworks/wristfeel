#!/usr/bin/env python3
"""check-test-infra's control of tools/slot_pool.py: separate processes on a pool
of two slots never hold more than two at once; a holder killed with SIGKILL gives
its share back; a small job that fits starts beside a waiting large one, but not
once the large one has waited the backfill bound; and a check's jobs queued in a
full pool run in the slot the check inherited as soon as it is free."""

import multiprocessing
import os
import signal
import sys
import threading
import time

sys.path.insert(0, sys.argv[1])
from slot_pool import Pool  # noqa: E402
from run_jobs import Slots  # noqa: E402

DIRECTORY = sys.argv[2]


def hold(events, index):
    pool = Pool(DIRECTORY, cpus=2, budget_mb=1000)
    ticket = pool.acquire(1, 100, f"t{index}")
    events.put((time.monotonic(), 1))
    time.sleep(0.3)
    events.put((time.monotonic(), -1))
    pool.release(ticket)


def grab_and_wait():
    Pool(DIRECTORY, cpus=2, budget_mb=1000).acquire(2, 100, "killed")
    time.sleep(60)


BOUND = 1.0


def timed(events, name, cpu, seconds, delay):
    time.sleep(delay)
    pool = Pool(DIRECTORY + "-backfill", cpus=3, budget_mb=1000, backfill_seconds=BOUND)
    ticket = pool.acquire(cpu, 10, name)
    events.put((name, time.monotonic()))
    time.sleep(seconds)
    pool.release(ticket)


def started(plan):
    """plan: [(name, cpu, hold seconds, start delay)] -> {name: start time}"""
    events = multiprocessing.Queue()
    workers = [multiprocessing.Process(target=timed, args=(events,) + item) for item in plan]
    origin = time.monotonic()
    for worker in workers:
        worker.start()
    times = dict(events.get() for _ in plan)
    for worker in workers:
        worker.join()
    return {name: moment - origin for name, moment in times.items()}


def occupy(seconds):
    pool = Pool(DIRECTORY + "-inherited", cpus=2, budget_mb=1000)
    ticket = pool.acquire(2, 10, "outsider")
    time.sleep(seconds)
    pool.release(ticket)


def inherited_slot_is_used():
    """Three 0.3 s jobs of a check that inherited one slot, while an outsider holds
    the whole pool for 4 s: all of them must run in the inherited slot."""
    outsider = multiprocessing.Process(target=occupy, args=(4.0,))
    outsider.start()
    time.sleep(0.5)
    os.environ["RISTAR_POOL_INHERITED"] = "1"
    slots = Slots(parallel=3, pool=Pool(DIRECTORY + "-inherited", cpus=2, budget_mb=1000))
    del os.environ["RISTAR_POOL_INHERITED"]

    def job():
        with slots.hold(10, label="inner"):
            time.sleep(0.3)

    start = time.monotonic()
    threads = [threading.Thread(target=job) for _ in range(3)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    elapsed = time.monotonic() - start
    outsider.join()
    return elapsed


def main():
    events = multiprocessing.Queue()
    workers = [multiprocessing.Process(target=hold, args=(events, i)) for i in range(6)]
    for worker in workers:
        worker.start()
    marks = sorted(events.get() for _ in range(2 * len(workers)))
    for worker in workers:
        worker.join()
    level = peak = 0
    for _, step in marks:
        level += step
        peak = max(peak, level)
    if peak > 2:
        print(f"pool control: {peak} holders at once on 2 slots")
        return 1
    victim = multiprocessing.Process(target=grab_and_wait)
    victim.start()
    time.sleep(0.5)
    os.kill(victim.pid, signal.SIGKILL)
    victim.join()
    start = time.monotonic()
    Pool(DIRECTORY, cpus=2, budget_mb=1000).acquire(2, 100, "after")
    if time.monotonic() - start > 5:
        print("pool control: a killed holder's share was not returned")
        return 1
    early = started([("holder", 2, 2.0, 0.0), ("large", 2, 0.1, 0.3), ("small", 1, 0.1, 0.6)])
    if not early["small"] < early["large"] or early["small"] > 1.5:
        print(f"pool control: a small job did not start beside a waiting large one: {early}")
        return 1
    late = started([("holder", 2, 3.0, 0.0), ("large", 2, 0.1, 0.3), ("small", 1, 0.1, 0.3 + BOUND + 0.5)])
    if late["small"] < late["large"]:
        print(f"pool control: a small job overtook a large one that had waited the bound: {late}")
        return 1
    elapsed = inherited_slot_is_used()
    if elapsed > 2.5:
        print(f"pool control: a check's queued jobs left its inherited slot idle ({elapsed:.1f} s for 0.9 s of jobs)")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
