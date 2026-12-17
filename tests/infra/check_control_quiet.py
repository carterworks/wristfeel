#!/usr/bin/env python3
"""Control for tools/quiet_machine.py: a shell whose command line only names
the heavy commands is not busy; a Python interpreter executing a scratch
tools/verify_leaf.py and a shell executing a scratch tests/play/check_play.sh
are busy under their kinds; an idle machine is quiet; and the old pgrep -f
pattern counts the waiting shell. No process is left behind."""

import argparse
import os
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def stop(process):
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


def main(argv):
    if os.environ.get("QUIET_CONTROL_NS") != "1":
        env = dict(os.environ, QUIET_CONTROL_NS="1")
        result = subprocess.run(
            ["unshare", "-Urpf", "--mount-proc", "--", sys.executable,
             str(Path(__file__).resolve()), *argv],
            env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        sys.stdout.write(result.stdout)
        return result.returncode
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--work", default=None)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    work = Path(args.work) if args.work else root / "build" / "work" / "remake" / "control-quiet"
    shutil.rmtree(work, ignore_errors=True)
    (work / "tools").mkdir(parents=True)
    (work / "tests" / "play").mkdir(parents=True)
    verifier = work / "tools" / "verify_leaf.py"
    verifier.write_text("import time\ntime.sleep(30)\n")
    play = work / "tests" / "play" / "check_play.sh"
    play.write_text("#!/usr/bin/env bash\nsleep 30\n")
    tool = [sys.executable, str(root / "tools" / "quiet_machine.py")]

    def run_tool():
        result = subprocess.run(tool, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        lines = result.stdout.strip().splitlines()
        return result.returncode, lines[-1] if lines else ""

    failures = []
    old_count = None
    processes = []
    try:
        waiting = subprocess.Popen(
            ["bash", "-c", "sleep 30; python3 tools/verify_leaf.py; bash tests/play/check_play.sh"],
            cwd=work, start_new_session=True)
        processes.append(waiting)
        time.sleep(0.3)
        code, line = run_tool()
        if code != 0 or line != "quiet-machine busy=0 kinds=":
            failures.append(f"waiting shell counted: rc={code} {line}")
        old = subprocess.run(["pgrep", "-f", "tests/play/[c]heck_play|tools/[v]erify_leaf"],
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        old_count = len([pid for pid in old.stdout.splitlines() if pid.strip()])
        stop(waiting)
        processes.remove(waiting)

        verifier_process = subprocess.Popen([sys.executable, str(verifier)],
                                            cwd=work, start_new_session=True)
        processes.append(verifier_process)
        time.sleep(0.3)
        code, line = run_tool()
        if code != 1 or line != "quiet-machine busy=1 kinds=verifier:1":
            failures.append(f"Python scratch verify_leaf.py not counted as verifier: rc={code} {line}")
        stop(verifier_process)
        processes.remove(verifier_process)

        play_process = subprocess.Popen(["bash", str(play)], cwd=work, start_new_session=True)
        processes.append(play_process)
        time.sleep(0.3)
        code, line = run_tool()
        if code != 1 or line != "quiet-machine busy=1 kinds=play:1":
            failures.append(f"shell scratch check_play.sh not counted as play: rc={code} {line}")
        stop(play_process)
        processes.remove(play_process)

        deadline = time.monotonic() + 5
        while True:
            code, line = run_tool()
            if (code == 0 and line == "quiet-machine busy=0 kinds=") or time.monotonic() >= deadline:
                break
            time.sleep(0.1)
        if code != 0 or line != "quiet-machine busy=0 kinds=":
            failures.append(f"idle machine not quiet: rc={code} {line}")
    finally:
        for process in processes:
            stop(process)

    alive = [process.pid for process in processes if process.poll() is None]
    code, line = run_tool()
    if alive or code != 0 or line != "quiet-machine busy=0 kinds=":
        failures.append(f"leftover process after control: alive={alive} rc={code} {line}")
    if old_count != 1:
        failures.append(f"old pgrep -f pattern on the waiting shell printed {old_count}, want 1")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(f"PASS: control-quiet cases=5/5 old_pgrep={old_count} leftover={len(alive)}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
