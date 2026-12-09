#!/usr/bin/env python3
"""Deferral-set rules and file format (tools/m68k/deferral.py).

Each case is a synthetic functions.json; one accepted set, then one violation
per rule, each of which must be refused with a message naming the address.
"""

import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools", "m68k"))

import deferral  # noqa: E402


def insn(address, hardware="no", writes_sr=False):
    return {"address": address, "cost": 28, "extra": False, "max_extra": 0,
            "hardware": hardware, "writes_sr": writes_sr}


def function(entry, instructions, edges=(), exits=(), ram=False):
    return {"address": entry, "instructions": list(instructions),
            "edges": [{"from": a, "to": b, "kind": k} for a, b, k in edges],
            "calls": [], "exits": list(exits), "ram": ram}


FUNCTIONS = [
    function(0x200, [insn(0x200), insn(0x202), insn(0x204, "unknown"),
                     insn(0x206)],
             [(0x200, 0x202, "fall"), (0x202, 0x204, "fall"),
              (0x204, 0x206, "fall")],
             [{"site": 0x206, "kind": "rts"}]),
    function(0x300, [insn(0x300), insn(0x302, "yes"), insn(0x308, writes_sr=True),
                     insn(0x30C), insn(0x30E)],
             [(0x300, 0x302, "fall"), (0x302, 0x308, "fall"),
              (0x308, 0x30C, "fall"), (0x30C, 0x30E, "fall")],
             [{"site": 0x30E, "kind": "rte"}]),
    function(0x400, [insn(0x400), insn(0x402), insn(0x404)],
             [(0x400, 0x402, "fall"), (0x402, 0x404, "fall")],
             [{"site": 0x404, "kind": "rts"}]),
    function(0x402, [insn(0x402), insn(0x404)],
             [(0x402, 0x404, "fall")], [{"site": 0x404, "kind": "rts"}]),
    function(0xFF9000, [insn(0xFF9000), insn(0xFF9002)],
             [(0xFF9000, 0xFF9002, "fall")],
             [{"site": 0xFF9002, "kind": "rts"}], ram=True),
]

REFUSED = [
    ("not an instruction", [0x201], {}, "not an instruction start"),
    ("shared tail", [0x404], {}, "shared by functions 000400, 000402"),
    ("entry", [0x300], {}, "function table entry"),
    ("ram segment", [0xFF9002], {}, "RAM-segment function"),
    ("hardware", [0x302], {}, "accesses hardware"),
    ("sr write", [0x308], {}, "writes SR"),
    ("after sr write", [0x30C], {}, "follows the SR write at 000308"),
    ("rte", [0x30E], {}, "is RTE"),
    ("sync point", [0x202], {0x202: 0x200}, "declared sync point of replacement 000200"),
]

FORMATS = [
    ("lowercase", "000a00\n", "six uppercase hex digits"),
    ("seven digits", "0000200\n", "six uppercase hex digits"),
    ("blank line", "000200\n\n000202\n", "six uppercase hex digits"),
    ("descending", "000202\n000200\n", "does not ascend"),
    ("duplicate", "000202\n000202\n", "does not ascend"),
    ("no final LF", "000200", "no LF"),
    ("CRLF", "000200\r\n", "six uppercase hex digits"),
]


def main():
    failures = 0
    count = 0

    def ok(name):
        nonlocal count
        count += 1
        print("ok %s" % name)

    def bad(name, detail):
        nonlocal failures
        failures += 1
        print("not ok %s: %s" % (name, detail))

    try:
        deferral.check(FUNCTIONS, [0x202, 0x204, 0x206])
        ok("interior addresses, a register-indirect access and an RTS")
    except deferral.DeferralError as error:
        bad("accepted set", error)

    for name, addresses, sync, expected in REFUSED:
        try:
            deferral.check(FUNCTIONS, addresses, sync)
        except deferral.DeferralError as error:
            if expected in str(error) and "%06X" % addresses[0] in str(error):
                ok("refuses %s" % name)
            else:
                bad(name, "wrong message: %s" % error)
        else:
            bad(name, "accepted")

    if deferral.parse_set("", "empty") == []:
        ok("empty file is the empty set")
    else:
        bad("empty file", "not empty")
    if deferral.parse_set("000200\n000202\n", "two") == [0x200, 0x202]:
        ok("two addresses")
    else:
        bad("two addresses", "wrong parse")
    for name, text, expected in FORMATS:
        try:
            deferral.parse_set(text, name)
        except deferral.DeferralError as error:
            if expected in str(error):
                ok("refuses %s" % name)
            else:
                bad(name, "wrong message: %s" % error)
        else:
            bad(name, "accepted")

    empty = deferral.table_source([])
    two = deferral.table_source([0x200, 0x202])
    if ("m68k_defer_len = 0u" in empty and "m68k_defer_len = 2u" in two
            and "0x000200u,\n  0x000202u," in two):
        ok("C table")
    else:
        bad("C table", two)
    if deferral.format_set([0x202, 0x200]) == "000200\n000202\n":
        ok("format sorts")
    else:
        bad("format", deferral.format_set([0x202, 0x200]))

    if failures:
        print("FAIL: check-sync-lists deferral rules: %d of %d cases failed"
              % (failures, failures + count))
        return 1
    print("deferral rules: %d cases passed" % count)
    return 0


if __name__ == "__main__":
    sys.exit(main())
