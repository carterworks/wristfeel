#!/usr/bin/env python3
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools"))

import liveness


def fail(reason):
    print("FAIL: check-liveness-table-control %s" % reason)
    return 1


def main():
    counts = {
        (0x100000, 0x100100): 100,
        (0x200000, 0x200200): 40,
        (0x200010, 0x200300): 5,
    }
    assumed = {0x200000, 0x200010}
    chosen = liveness.choose_table_control_pair(counts, assumed)
    expected = (0x200000, 0x200200, 40)
    if chosen != expected:
        return fail("chose %r, expected %r" % (chosen, expected))

    widened_only = {
        (0x100000, 0x100100): 100,
        (0x100010, 0x100200): 3,
    }
    try:
        liveness.choose_table_control_pair(widened_only, assumed)
    except liveness.TableControlError as error:
        if "no assumed-bound pair is executed" not in str(error):
            return fail("widened-only failure was %r" % str(error))
    else:
        return fail("widened-only input was accepted")
    print("PASS: check-liveness-table-control chosen=assumed widened_only=fail")
    return 0


if __name__ == "__main__":
    sys.exit(main())
