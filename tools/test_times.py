#!/usr/bin/env python3
"""Per-check time table of a test run, its comparison with the last landed pass,
and the suite's time budget (docs/notes/test_speed.md).

    test_times.py start STATE                         note the machine's CPU counters
    test_times.py report TIMES --start STATE --suite NAME [--baseline FILE] [--budget S] [--out FILE]
    test_times.py baseline TIMES                      print TIMES as a new baseline file

TIMES holds lines `LABEL seconds cpu max_rss_mb exit` (tests/infra/measured.py).
A check is flagged SLOWER when it took more than 10% and more than 5 s longer
than in the baseline (tests/infra/test_times.txt, written by the integrator from
the landing run's table).

The budget is judged on the suite's wall time corrected for other work on the
machine: from /proc/stat the other processes' CPU time during the run is known,
so when the machine was oversubscribed the wall time is divided by the factor
(this run's cores + others' cores) / cores, never by more.  The correction can
only excuse load that was measured; on a quiet machine adjusted = wall.
"""

import argparse
import os
import sys
import time
from pathlib import Path

SLOWER_RATIO = 1.10
SLOWER_SECONDS = 5.0


def cpu_counters():
    fields = Path("/proc/stat").read_text().splitlines()[0].split()[1:]
    ticks = [int(value) for value in fields]
    idle = ticks[3] + ticks[4]
    return sum(ticks[:8]) - idle


def start(path):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_text(f"{time.time():.3f} {cpu_counters()} {os.getloadavg()[0]:.2f}\n")
    return 0


def read_times(path):
    rows = []
    if not Path(path).is_file():
        return rows
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        label, seconds, cpu, rss, code = line.split()[:5]
        rows.append((label, float(seconds), None if cpu == "-" else float(cpu),
                     None if rss == "-" else int(rss), int(code)))
    return rows


def report(args):
    rows = read_times(args.times)
    baseline = {row[0]: row for row in read_times(args.baseline)} if args.baseline else {}
    started, busy_before, load_before = Path(args.start).read_text().split()
    wall = time.time() - float(started)
    hz = os.sysconf("SC_CLK_TCK")
    machine_cpu = (cpu_counters() - int(busy_before)) / hz
    own_cpu = sum(row[2] or 0 for row in rows)
    others_cpu = max(0.0, machine_cpu - own_cpu)
    cores = os.cpu_count() or 1
    factor = max(1.0, (own_cpu + others_cpu) / (wall * cores)) if wall > 0 else 1.0
    adjusted = wall / factor

    lines = [f"== {args.suite}: time per check (seconds wall, cpu; peak MiB of the largest process; "
             f"baseline {args.baseline or 'none'})",
             f"{'check':32} {'seconds':>8} {'cpu':>8} {'max_rss':>8} {'baseline':>9}  note"]
    slower = []
    for label, seconds, cpu, rss, code in rows:
        base = baseline.get(label)
        note = "" if code == 0 else f"exit={code}"
        base_text = "-"
        if base:
            base_text = f"{base[1]:.0f}"
            if seconds > base[1] * SLOWER_RATIO and seconds - base[1] > SLOWER_SECONDS:
                note = (note + " " if note else "") + f"SLOWER by {seconds - base[1]:.0f} s"
                slower.append(label)
        lines.append(f"{label:32} {seconds:8.0f} {cpu if cpu is not None else 0:8.0f} "
                     f"{rss if rss is not None else 0:8d} {base_text:>9}  {note}".rstrip())
    load_after = os.getloadavg()[0]
    lines.append(f"{args.suite} total: wall={wall:.0f} s cpu={own_cpu:.0f} s others_cpu={others_cpu:.0f} s "
                 f"cores={cores} load={float(load_before):.1f}->{load_after:.1f} adjusted={adjusted:.0f} s"
                 + (f" budget={args.budget:.0f} s" if args.budget else ""))
    if slower:
        lines.append(f"{args.suite}: SLOWER than the baseline: {' '.join(slower)}")
    text = "\n".join(lines) + "\n"
    sys.stdout.write(text)
    if args.out:
        Path(args.out).parent.mkdir(parents=True, exist_ok=True)
        Path(args.out).write_text(text + "".join(
            f"{label} {seconds:.1f} {cpu if cpu is not None else '-'} {rss if rss is not None else '-'} {code}\n"
            for label, seconds, cpu, rss, code in rows))
    if args.budget and adjusted > args.budget:
        print(f"FAIL: {args.suite} budget {adjusted:.0f} > {args.budget:.0f} "
              f"(wall {wall:.0f} s, others' load corrected by {factor:.2f})")
        return 1
    return 0


def baseline(times):
    print("# Per-check times of the last landed pass's ./dev test (tools/test_times.py baseline).")
    print("# label seconds cpu max_rss_mb exit; written by the integrator only.")
    for label, seconds, cpu, rss, code in read_times(times):
        print(f"{label} {seconds:.1f} {cpu if cpu is not None else '-'} {rss if rss is not None else '-'} {code}")
    return 0


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    p_start = sub.add_parser("start")
    p_start.add_argument("state")
    p_report = sub.add_parser("report")
    p_report.add_argument("times")
    p_report.add_argument("--start", required=True)
    p_report.add_argument("--suite", required=True)
    p_report.add_argument("--baseline")
    p_report.add_argument("--budget", type=float)
    p_report.add_argument("--out")
    p_base = sub.add_parser("baseline")
    p_base.add_argument("times")
    args = parser.parse_args(argv)
    if args.command == "start":
        return start(args.state)
    if args.command == "report":
        return report(args)
    return baseline(args.times)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
