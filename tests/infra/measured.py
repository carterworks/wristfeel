#!/usr/bin/env python3
"""Run one command and report its wall time and the peak RSS of its largest process.

    python3 tests/infra/measured.py LABEL -- COMMAND...

The command's output passes through unchanged; one line
`measured: LABEL seconds=<s> max_rss=<MiB>M exit=<code>` goes to stderr after
it, so `./dev test` names the check that grows.  max_rss is the largest single
descendant process (getrusage RUSAGE_CHILDREN), not the sum of parallel jobs;
the whole run's cgroup peak is `RISTAR_MEM_REPORT=1`.
"""

import resource
import subprocess
import sys
import time


def main(argv):
    if len(argv) < 3 or argv[1] != "--":
        print("usage: measured.py LABEL -- COMMAND...", file=sys.stderr)
        return 2
    label, command = argv[0], argv[2:]
    start = time.monotonic()
    code = subprocess.call(command)
    seconds = time.monotonic() - start
    max_rss_kib = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    sys.stdout.flush()
    print("measured: %s seconds=%.0f max_rss=%dM exit=%d"
          % (label, seconds, max_rss_kib // 1024, code), file=sys.stderr)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
