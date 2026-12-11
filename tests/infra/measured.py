#!/usr/bin/env python3
"""Run one command and report its wall time, CPU time and the peak RSS of its largest process.

    python3 tests/infra/measured.py LABEL [--times FILE] -- COMMAND...

The command's output passes through unchanged; one line
`measured: LABEL seconds=<s> cpu=<s> max_rss=<MiB>M exit=<code>` goes to stderr
after it, so `./dev test` names the check that grows.  With --times the same
numbers are appended to FILE as `LABEL seconds cpu max_rss_mb exit` for
tools/test_times.py.  max_rss is the largest single descendant process
(getrusage RUSAGE_CHILDREN), not the sum of parallel jobs; cpu is the user plus
system time of every descendant that was waited for.
"""

import fcntl
import resource
import subprocess
import sys
import time


def main(argv):
    times = None
    if len(argv) >= 3 and argv[1] == "--times":
        times = argv[2]
        argv = argv[:1] + argv[3:]
    if len(argv) < 3 or argv[1] != "--":
        print("usage: measured.py LABEL [--times FILE] -- COMMAND...", file=sys.stderr)
        return 2
    label, command = argv[0], argv[2:]
    start = time.monotonic()
    code = subprocess.call(command)
    seconds = time.monotonic() - start
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu = usage.ru_utime + usage.ru_stime
    max_rss_mib = usage.ru_maxrss // 1024
    sys.stdout.flush()
    print("measured: %s seconds=%.0f cpu=%.0f max_rss=%dM exit=%d"
          % (label, seconds, cpu, max_rss_mib, code), file=sys.stderr)
    if times:
        with open(times, "a", encoding="utf-8") as table:
            fcntl.flock(table, fcntl.LOCK_EX)
            table.write("%s %.1f %.1f %d %d\n" % (label, seconds, cpu, max_rss_mib, code))
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
