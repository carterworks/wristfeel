#!/usr/bin/env python3
"""Control for the display lock wrapper: available memory is read again after the
pool share is taken and the running line prints that figure; the wrapper kills its
child when it is killed by a catchable signal."""

import argparse
import os
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    try:
        state = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[0]
        return state != "Z"
    except OSError:
        return False


def real_available_mb():
    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) // 1024
    return 0


def shared_pool_path(root):
    result = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "--path-format=absolute", "--git-common-dir"],
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    if result.returncode == 0 and result.stdout.strip():
        return Path(result.stdout.strip()) / "ristar-slots"
    return root / "build" / ".slots"


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "check-test-suite-controls" / "control-display-lock"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    tools = str(root / "tools")
    env = dict(os.environ)
    for key in ("RISTAR_SLOT_POOL", "RISTAR_POOL_INHERITED", "RISTAR_POOL_INHERITED_CPU",
                "RISTAR_POOL_INHERITED_MEM", "RISTAR_POOL_MEMORY_MB_FILE",
                "RISTAR_POOL_WAIT_SECONDS"):
        env.pop(key, None)
    failures = []
    memory_driver = work / "memory_driver.py"
    memory_driver.write_text(
        "import sys\n"
        f"sys.path.insert(0, {tools!r})\n"
        "import slot_pool\n"
        "calls = iter([1000, 5000, 2500, 4200])\n"
        "readings = []\n"
        "def fake_available():\n"
        "    value = next(calls, 4200)\n"
        "    readings.append(value)\n"
        "    return value\n"
        "slot_pool.available_mb = fake_available\n"
        "slot_pool.time.sleep = lambda seconds: None\n"
        "rc = slot_pool.exclusive('control-memory', [sys.executable, '-c', \"print('child-ran')\"])\n"
        "print('readings=' + ','.join(str(value) for value in readings))\n"
        "print('rc=' + str(rc))\n")
    result = subprocess.run([sys.executable, str(memory_driver)], env=env,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    out = result.stdout
    running = [line for line in out.splitlines() if "; running" in line]
    waits = [line for line in out.splitlines() if "below 3000 MB; waiting" in line]
    if result.returncode != 0 or "child-ran" not in out:
        failures.append(f"memory recheck driver failed: {out.strip()}")
    if len(waits) < 2:
        failures.append(f"display lock did not wait again after the pool share: {out.strip()}")
    if not running or "MemAvailable=4200 MB" not in running[-1]:
        failures.append(f"running line does not print the later memory figure: {running[-1] if running else out.strip()}")
    if "readings=1000,5000,2500,4200" not in out:
        failures.append(f"available memory was not read again after the pool share: {out.strip()}")

    pool_env = dict(env, RISTAR_SLOT_POOL=str(work / "private-pool"))
    exclusive_driver = work / "exclusive_driver.py"
    exclusive_driver.write_text(
        "import sys\n"
        f"sys.path.insert(0, {tools!r})\n"
        "import slot_pool\n"
        "slot_pool.available_mb = lambda: 5000\n"
        "sys.exit(slot_pool.main(['exclusive', 'control-inherited', '--', "
        "sys.executable, '-c', 'print(\"child-ran\")']))\n")
    plain = subprocess.run([sys.executable, str(exclusive_driver)], env=pool_env,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    plain_out = plain.stdout.strip().replace("\n", " | ")
    if plain.returncode != 0 or "child-ran" not in plain.stdout:
        failures.append(f"plain exclusive request failed: {plain_out}")
    if any("./dev <target>" in line for line in plain.stdout.splitlines()):
        failures.append(f"plain exclusive request printed the inherited-share line: {plain_out}")
    held = subprocess.run([sys.executable, str(root / "tools" / "slot_pool.py"), "hold",
                           "1", "100", "control-hold", "--", sys.executable, str(exclusive_driver)],
                          env=pool_env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    held_out = held.stdout.strip().replace("\n", " | ")
    lines = held.stdout.splitlines()
    warned = [line for line in lines if "./dev <target>" in line]
    running = [line for line in lines if "; running" in line]
    if held.returncode != 0 or "child-ran" not in held.stdout:
        failures.append(f"exclusive request under a hold failed: {held_out}")
    if len(warned) != 1 or "inherited pool share" not in warned[0]:
        failures.append(f"exclusive request under a hold did not print one inherited-share line: {held_out}")
    elif running and lines.index(warned[0]) > lines.index(running[0]):
        failures.append(f"inherited-share line came after the running line: {held_out}")

    hook_driver = work / "hook_driver.py"
    hook_driver.write_text(
        "import sys\n"
        f"sys.path.insert(0, {tools!r})\n"
        "import slot_pool\n"
        "print(slot_pool.available_mb(), slot_pool.wait_poll_seconds())\n")
    fake_private = work / "private-memory.mb"
    fake_private.write_text("777\n")
    real_before = real_available_mb()
    private = subprocess.run(
        [sys.executable, str(hook_driver)],
        env=dict(env, RISTAR_SLOT_POOL=str(work / "private-hook-pool"),
                 RISTAR_POOL_MEMORY_MB_FILE=str(fake_private),
                 RISTAR_POOL_WAIT_SECONDS="0.01"),
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    real_after = real_available_mb()
    private_fields = private.stdout.split()
    if (private.returncode != 0 or len(private_fields) < 2 or
            int(private_fields[0]) != 777 or float(private_fields[1]) != 0.01):
        failures.append(f"private pool did not read the memory hook: {private.stdout.strip()}")
    fake_shared = work / "shared-memory.mb"
    fake_shared.write_text("99999999\n")
    shared_before = real_available_mb()
    shared = subprocess.run(
        [sys.executable, str(hook_driver)],
        env=dict(env, RISTAR_SLOT_POOL=str(shared_pool_path(root)),
                 RISTAR_POOL_MEMORY_MB_FILE=str(fake_shared),
                 RISTAR_POOL_WAIT_SECONDS="0.001"),
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    shared_after = real_available_mb()
    shared_fields = shared.stdout.split()
    shared_read = int(shared_fields[0]) if shared_fields and shared_fields[0].lstrip("-").isdigit() else None
    shared_poll = None
    if len(shared_fields) >= 2:
        try:
            shared_poll = float(shared_fields[1])
        except ValueError:
            pass
    if shared.returncode != 0 or shared_read is None or shared_read == 99999999 or \
            shared_poll != 20.0 or not (shared_before - 512 <= shared_read <= shared_after + 512):
        failures.append(
            f"shared pool did not ignore the memory hook: {shared.stdout.strip()} "
            f"real={shared_before}..{shared_after}")
    print(f"hook: private_pool fake_mb=777 read={private_fields[0] if private_fields else 'none'} "
          f"poll={private_fields[1] if len(private_fields) > 1 else 'none'} "
          f"real_memavailable_before={real_before} real_memavailable_after={real_after} "
          f"unchanged={'yes' if real_before == real_after else 'no'}")
    print(f"hook: shared_pool fake_mb=99999999 read={shared_read} poll={shared_poll} "
          f"real_memavailable_before={shared_before} real_memavailable_after={shared_after} "
          f"real_read={'yes' if shared_read is not None and shared_read != 99999999 else 'no'}")

    pidfile = work / "child.pid"
    signal_driver = work / "signal_driver.py"
    signal_driver.write_text(
        "import sys\n"
        f"sys.path.insert(0, {tools!r})\n"
        "import slot_pool\n"
        "slot_pool.available_mb = lambda: 5000\n"
        f"command = ['bash', '-c', 'echo $$ > {pidfile}; exec sleep 60']\n"
        "sys.exit(slot_pool.main(['exclusive', 'control-signal', '--'] + command))\n")
    child = None
    driver = subprocess.Popen([sys.executable, str(signal_driver)], env=env,
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    deadline = time.monotonic() + 10
    while not pidfile.exists() and time.monotonic() < deadline and driver.poll() is None:
        time.sleep(0.05)
    if not pidfile.exists():
        failures.append("signal driver never started its child")
    else:
        child = int(pidfile.read_text().strip())
        time.sleep(0.2)
        driver.send_signal(signal.SIGTERM)
        try:
            driver.wait(timeout=10)
        except subprocess.TimeoutExpired:
            driver.kill()
            driver.wait()
            failures.append("display lock wrapper ignored SIGTERM")
        deadline = time.monotonic() + 5
        while alive(child) and time.monotonic() < deadline:
            time.sleep(0.1)
        if alive(child):
            failures.append(f"wrapper killed by SIGTERM left its child {child} running")
            try:
                os.kill(child, signal.SIGKILL)
            except ProcessLookupError:
                pass
    if child is not None and alive(child):
        try:
            os.kill(child, signal.SIGKILL)
        except ProcessLookupError:
            pass
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print("PASS: control-display-lock memory_reread=4200 child_killed_on_sigterm=yes "
          "outer_share_warning=yes hook_private_pool_only=yes")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
