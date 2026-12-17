#!/usr/bin/env python3
"""Private-pool control for a holder whose own child needs another pool share.

A holder takes 1 CPU / 200 MB and then starts a child that asks for 2 CPU /
400 MB, while an exclusive waiter for the whole pool has already waited past
the backfill bound.  On the old pool the exclusive waiter can never fit while
the holder lives and the child may not pass it, so neither finishes.  The
fixed pool lets the holder's descendant through while it fits; the holder then
releases and the exclusive waiter runs.
"""

import argparse
import os
import select
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

WORKER = r'''
import subprocess, sys, time
from pathlib import Path
sys.path.insert(0, sys.argv[1])
from slot_pool import Pool

mode, pool_dir, go = sys.argv[2], sys.argv[3], Path(sys.argv[4])
pool = Pool(pool_dir, cpus=10, budget_mb=6144)
if mode == "holder":
    ticket = pool.acquire(1, 200, "deadlock-holder")
    print("holder-held", flush=True)
    while not go.exists():
        time.sleep(0.05)
    child = subprocess.run([sys.executable, __file__, sys.argv[1], "child", pool_dir, str(go)],
                           stdout=sys.stdout, stderr=sys.stderr)
    pool.release(ticket)
    sys.exit(child.returncode)
if mode == "child":
    ticket = pool.acquire(2, 400, "deadlock-child")
    print("child-started", flush=True)
    time.sleep(0.05)
    pool.release(ticket)
elif mode == "exclusive":
    ticket = pool.acquire(10, 6144, "deadlock-exclusive")
    print("exclusive-started", flush=True)
    time.sleep(0.1)
    pool.release(ticket)
'''


def read_line(proc, timeout):
    deadline = time.monotonic() + timeout
    data = b""
    while time.monotonic() < deadline:
        left = max(0.0, deadline - time.monotonic())
        ready, _, _ = select.select([proc.stdout], [], [], min(0.1, left))
        if not ready:
            if proc.poll() is not None:
                break
            continue
        chunk = os.read(proc.stdout.fileno(), 1)
        if not chunk:
            break
        data += chunk
        if chunk == b"\n":
            return data.decode(errors="replace").strip()
    return data.decode(errors="replace").strip()


def stop(proc):
    if proc is None:
        return
    if proc.poll() is None:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    try:
        proc.wait(timeout=2)
    except subprocess.TimeoutExpired:
        pass


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--pool-src", default=str(ROOT / "tools" / "slot_pool.py"))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    work = Path(args.work) if args.work else ROOT / "build" / "work" / "control-pool-deadlock"
    shutil.rmtree(work, ignore_errors=True)
    (work / "tools").mkdir(parents=True)
    shutil.copy2(args.pool_src, work / "tools" / "slot_pool.py")
    worker = work / "worker.py"
    worker.write_text(WORKER)
    pool_dir = work / "pool"
    go = work / "go"
    env = dict(os.environ, RISTAR_SLOT_POOL=str(pool_dir))
    for key in ("RISTAR_POOL_INHERITED", "RISTAR_POOL_INHERITED_CPU", "RISTAR_POOL_INHERITED_MEM"):
        env.pop(key, None)
    base = [sys.executable, str(worker), str(work / "tools"), "", str(pool_dir), str(go)]
    holder = exclusive = None
    failures = []
    try:
        holder = subprocess.Popen(base[:3] + ["holder", str(pool_dir), str(go)],
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                  text=False, env=env, start_new_session=True)
        if read_line(holder, 3) != "holder-held":
            failures.append("holder did not take its share")
        else:
            exclusive = subprocess.Popen(base[:3] + ["exclusive", str(pool_dir), str(go)],
                                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                         text=False, env=env, start_new_session=True)
            time.sleep(5.5)
            if exclusive.poll() is not None:
                failures.append("exclusive waiter exited before the holder's child ran")
            go.write_text("go\n")
            line = read_line(holder, 4)
            if line != "child-started":
                failures.append(f"holder's child did not start while the holder lived (got {line!r})")
            else:
                ex_line = read_line(exclusive, 4)
                if ex_line != "exclusive-started":
                    failures.append(f"exclusive waiter did not start after the holder finished (got {ex_line!r})")
                wait = holder.wait(timeout=4)
                if wait != 0:
                    failures.append(f"holder exited {wait}")
    except (OSError, subprocess.TimeoutExpired) as error:
        failures.append(str(error))
    finally:
        stop(holder)
        stop(exclusive)
    if failures:
        print("FAIL: control-pool-deadlock " + "; ".join(failures))
        return 1
    print("PASS: control-pool-deadlock holder_with_child=ran exclusive_after=ran")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
