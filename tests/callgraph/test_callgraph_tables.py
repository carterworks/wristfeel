#!/usr/bin/env python3
"""Unit tests for the table part of tools/callgraph.py.

The whole-ROM check is `./dev check-callgraph-tables`; these tests pin the
encoding arithmetic and the line format on small synthetic tables so a change
to the reader or formatter fails before the slow analysis runs.
"""

import importlib.util
import os
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def load_callgraph():
    path = os.path.join(ROOT, "tools", "callgraph.py")
    spec = importlib.util.spec_from_file_location("callgraph_tables_test", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class Image:
    def __init__(self):
        self.flat = bytearray(0x20000)

    def put_word(self, address, value):
        self.flat[address] = (value >> 8) & 0xFF
        self.flat[address + 1] = value & 0xFF

    def put_long(self, address, value):
        self.put_word(address, (value >> 16) & 0xFFFF)
        self.put_word(address + 2, value & 0xFFFF)

    def read_word(self, address):
        if address < 0 or address + 2 > len(self.flat):
            return None
        return (self.flat[address] << 8) | self.flat[address + 1]

    def read_long(self, address):
        high = self.read_word(address)
        low = self.read_word(address + 2)
        if high is None or low is None:
            return None
        return (high << 16) | low


def record(base, entries, stride, encoding, recovered=None, trailing=False):
    return {
        "base": base,
        "entries": entries,
        "recovered": entries if recovered is None else recovered,
        "stride": stride,
        "encoding": encoding,
        "trailing": trailing,
    }


def main():
    callgraph = load_callgraph()
    masks = callgraph.mask
    tests = 0

    def check(condition, message):
        if not condition:
            print("FAIL: callgraph-tables-unit %s" % message)
            sys.exit(1)

    image = Image()
    image.put_long(0x100, 0x0001234)
    image.put_long(0x104, 0x0ABCDEF)
    long_record = record(0x100, 2, 4, callgraph.ENCODING_LONG)
    check(callgraph.verify_table_entry(image, long_record, 0, 0x0001234) == [],
          "long slot 0")
    check(callgraph.verify_table_entry(image, long_record, 1, 0x0ABCDEF) == [],
          "long slot 1")
    check(callgraph.verify_table_entry(image, long_record, 1, 0x1234) != [],
          "long slot reports a wrong target")
    tests += 3

    image.put_word(0x200, 0x0010)
    image.put_word(0x202, 0xFFF0)
    unsigned = record(0x200, 2, 2, callgraph.ENCODING_OFFSET)
    signed = record(0x200, 2, 2, callgraph.ENCODING_OFFSET_SIGNED)
    check(callgraph.verify_table_entry(image, unsigned, 0, 0x210) == [],
          "unsigned offset low slot")
    check(callgraph.verify_table_entry(image, unsigned, 1, 0x101F0) == [],
          "unsigned offset wraps in 24 bits")
    check(callgraph.verify_table_entry(image, signed, 1, 0x1F0) == [],
          "signed offset is relative to the table base")
    check(callgraph.verify_table_entry(image, signed, 1, 0x101F0) != [],
          "signed offset rejects the unsigned target")
    tests += 4

    check(callgraph.table_encoding(image, 0x200, [0x210, 0x101F0], 2, "offset")
          == callgraph.ENCODING_OFFSET, "ambiguous words report unsigned")
    check(callgraph.table_encoding(image, 0x200, [0x210, 0x1F0], 2, "offset")
          == callgraph.ENCODING_OFFSET_SIGNED, "high words report signed")
    tests += 2

    image.put_word(0x300, 0x6002)
    branch = record(0x300, 2, 2, callgraph.ENCODING_BRANCH)
    check(callgraph.verify_table_entry(image, branch, 0, 0x300) == [],
          "branch slot address is the target")
    check(callgraph.verify_table_entry(image, branch, 1, 0x302) != [],
          "branch slot rejects a non-branch entry")
    trailing = record(0x300, 2, 2, callgraph.ENCODING_BRANCH,
                      trailing=True)
    check(callgraph.verify_table_entry(image, trailing, 1, 0x302) == [],
          "trailing code entry is accepted")
    tests += 3

    split, inner = callgraph.table_split(0x3B24, 472, 4, [0x3B24, 0x3B84])
    check((split, inner) == (24, 0x3B84), "mode table splits at the object table")
    split, inner = callgraph.table_split(0x3B84, 448, 4, [0x3B24, 0x3B84])
    check((split, inner) == (448, None), "inner table is not split")
    tests += 2

    lines = []
    callgraph.append_edge_lines(lines, "->", 0x528, {
        "kinds": ["call", "call-table"],
        "table_edges": [{"kind": "call-table", "table": 0x3B24, "slot": 2,
                         "site": 0x4FE}],
    })
    check(lines == [
        "  -> 000528 call",
        "  -> 000528 call-table table=003B24 slot=2 site=0004FE",
    ], "edge lines append the table fields last")
    tests += 1

    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as handle:
        handle.write("\n".join([
            "0004EC fn_0004EC bytes=1 insns=1",
            "  -> 000528 call-table table=003B24 slot=0 site=0004FE",
            "  <- 004ECA call-table table=003B84 slot=3 site=004EDC",
            "",
        ]))
        path = handle.name
    try:
        placements, count, problems = callgraph.parse_txt_placements(path)
    finally:
        os.unlink(path)
    check(problems == [], "txt parser reports no problems")
    check(count == 2, "txt parser counts both edge directions")
    check(placements == {
        (0x4EC, 0x528, "call-table", 0x3B24, 0, 0x4FE),
        (0x4ECA, 0x4EC, "call-table", 0x3B84, 3, 0x4EDC),
    }, "txt parser reads both edge directions")
    tests += 3

    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as handle:
        handle.write("\n".join([
            "tables: 1 (table edges 2)",
            "  base=003B24 entries=24 recovered=472 stride=4 "
            "encoding=long-absolute kind=long sites=0004FE name=-",
            "suspect: table 003B24 entries run into table 003B84 at slot 24",
            "",
        ]))
        path = handle.name
    try:
        records, suspects, header = callgraph.parse_txt_tables(path)
    finally:
        os.unlink(path)
    check(header == (1, 2), "txt tables header is read")
    check(records == {0x3B24: (24, 472, 4, "long-absolute", "long",
                               ["0004FE"], "-")}, "txt table line is read")
    check(suspects == {0x3B24}, "txt suspect line is read")
    tests += 3

    check(masks(0x1001234) == 0x1234, "mask helper is available")
    tests += 1

    document = {
        "tables": [
            {"base": 0x100, "entries": 2, "recovered": 4, "stride": 4,
             "encoding": callgraph.ENCODING_LONG, "kind": "long", "name": None},
            {"base": 0x108, "entries": 2, "recovered": 2, "stride": 4,
             "encoding": callgraph.ENCODING_LONG, "kind": "long", "name": None},
        ],
        "functions": [
            {"address": 0x200, "name": "fn_000200", "callers": [], "callees": [
                {"to": 0x528, "kinds": ["call-table"], "sites": [0x210],
                 "table_edges": [
                     {"kind": "call-table", "table": 0x100, "slot": 0,
                      "site": 0x210},
                     {"kind": "call-table", "table": 0x100, "slot": 2,
                      "site": 0x210},
                 ]},
            ]},
            {"address": 0x230, "name": "fn_000230", "callers": [], "callees": [
                {"to": 0x528, "kinds": ["call-table"], "sites": [0x240],
                 "table_edges": [
                     {"kind": "call-table", "table": 0x108, "slot": 0,
                      "site": 0x240},
                 ]},
            ]},
            {"address": 0x528, "name": "fn_000528", "callers": [], "callees": []},
        ],
    }
    report, facts = callgraph.table_target_report(document, 0x528, {})
    check(facts["tables"] == 2, "table-target groups the reassigned slot")
    check(len(facts["facts"][0x100]["slots"]) == 1,
          "outer table keeps only its own slot")
    check(set(facts["facts"][0x108]["slots"][0]) == {0x210, 0x240},
          "reassigned slot keeps the over-wide dispatcher")
    check(any("over-wide range are reported under table 000108" in line
              for line in report), "table-target explains the reassignment")
    tests += 4

    direct = {
        "tables": [],
        "functions": [
            {"address": 0x300, "name": "fn_000300", "callers": [], "callees": [
                {"to": 0x528, "kinds": ["call"], "sites": [0x300],
                 "table_edges": []},
            ]},
            {"address": 0x528, "name": "fn_000528", "callees": [], "callers": [
                {"from": 0x300, "kinds": ["call"], "sites": [0x300],
                 "table_edges": []},
            ]},
        ],
    }
    report, facts = callgraph.table_target_report(direct, 0x528, {})
    check(facts is not None and facts["tables"] == 0,
          "direct-only function has no table facts")
    check(any("reached by direct calls only" in line for line in report),
          "direct-only function says so")
    check(any("000300 call" in line for line in report),
          "direct-only function lists its callers")
    tests += 3
    print("PASS: callgraph-tables-unit tests=%d" % tests)
    return 0


if __name__ == "__main__":
    sys.exit(main())
