#!/usr/bin/env python3
"""Control that ./dev treats suites-record like test-*: it takes the heavy lock
and runs under the same memory cap."""

import argparse
import os
import shutil
import stat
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
    work = Path(args.work) if args.work else root / "build" / "work" / "b4" / "control-dev"
    shutil.rmtree(work, ignore_errors=True)
    sb = work / "sandbox"
    fake = work / "bin"
    sb.mkdir(parents=True)
    fake.mkdir(parents=True)
    shutil.copy2(root / "dev", sb / "dev")
    (sb / "dev").chmod((sb / "dev").stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    (sb / "Makefile").write_text(
        "suites-record:\n\t@echo ran-suites-record; cat build/.locks/heavy.info 2>/dev/null || true\n"
        "test-fast:\n\t@echo ran-test-fast; cat build/.locks/heavy.info 2>/dev/null || true\n"
        "landing-record:\n\t@echo ran-landing-record; cat build/.locks/heavy.info 2>/dev/null || true\n")
    log = work / "systemd-run.log"
    fake_systemd = fake / "systemd-run"
    fake_systemd.write_text(
        "#!/usr/bin/env bash\n"
        "printf '%s\\n' \"$*\" >> \"$FAKE_SYSTEMD_LOG\"\n"
        "while [ $# -gt 0 ]; do\n"
        "  if [ \"$1\" = -- ]; then shift; exec \"$@\"; fi\n"
        "  shift\n"
        "done\n"
        "exit 0\n")
    fake_systemd.chmod(0o755)
    env = dict(os.environ)
    for key in ("RISTAR_POOL_INHERITED", "RISTAR_POOL_INHERITED_CPU", "RISTAR_POOL_INHERITED_MEM",
                "RISTAR_HEAVY_LOCK_HELD", "RISTAR_MEM_CAPPED", "RISTAR_MEM_MAX", "RISTAR_MEM_REPORT"):
        env.pop(key, None)
    env.update({"RISTAR_DEV_SHELL": "1", "RISTAR_SLOT_POOL": str(work / "pool"),
                "FAKE_SYSTEMD_LOG": str(log), "PATH": f"{fake}:{os.environ.get('PATH', '')}"})
    failures = []
    caps = {}
    for target in ("test-fast", "suites-record", "landing-record"):
        shutil.rmtree(sb / "build", ignore_errors=True)
        log.write_text("")
        result = subprocess.run([str(sb / "dev"), target], cwd=sb, env=env,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        out = result.stdout
        if result.returncode != 0 or f"ran-{target}" not in out:
            failures.append(f"{target}: dev run failed: {out.strip()}")
        if f"targets={target}" not in out:
            failures.append(f"{target}: heavy lock was not held (output: {out.strip()})")
        cap_lines = [line for line in log.read_text().splitlines() if "MemoryMax=" in line]
        cap = ""
        if cap_lines:
            for token in cap_lines[-1].split():
                if token.startswith("MemoryMax="):
                    cap = token
        caps[target] = cap
    if caps.get("suites-record") != "MemoryMax=8192M":
        failures.append(f"suites-record memory cap is not 8192M: {caps.get('suites-record')}")
    if caps.get("suites-record") != caps.get("test-fast"):
        failures.append(f"suites-record cap differs from test-fast: {caps}")
    if caps.get("landing-record") != "MemoryMax=8192M":
        failures.append(f"landing-record memory cap is not 8192M: {caps.get('landing-record')}")
    if caps.get("landing-record") != caps.get("suites-record"):
        failures.append(f"landing-record cap differs from suites-record: {caps}")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(f"PASS: control-dev suites-record heavy_lock=yes cap=8192M same_as_test-fast=yes landing_record=yes")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
