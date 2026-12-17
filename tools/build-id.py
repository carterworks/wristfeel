#!/usr/bin/env python3
"""Write the build identity side file beside the binaries, write-if-changed."""
import os
import subprocess
import sys


def main(argv):
    if len(argv) != 1:
        return 2
    path = argv[0]
    try:
        commit = subprocess.check_output(["git", "rev-parse", "--short", "HEAD"],
                                         text=True, stderr=subprocess.DEVNULL).strip()
    except (OSError, subprocess.CalledProcessError):
        commit = "unknown"
    text = "commit %s at build time\n" % commit
    try:
        with open(path, "r", encoding="utf-8") as handle:
            if handle.read() == text:
                return 0
    except OSError:
        pass
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    tmp = "%s.tmp.%d" % (path, os.getpid())
    with open(tmp, "w", encoding="utf-8") as handle:
        handle.write(text)
    os.replace(tmp, path)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
