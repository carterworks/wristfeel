#!/usr/bin/env python3
"""Deferral sets: the file format, the rules a set must obey, the C table.

    python3 tools/m68k/deferral.py table --functions build/gen/functions.json \
        --replacements src/game/replacements.txt --set FILE --out FILE.c

A deferral set is one six-digit uppercase hex instruction address per line,
LF, strictly ascending; an empty file is the empty set.  The rig reads the same
file with `--defer`.  `table` checks the set against the translation's
metadata and writes the C array that a deferral-capable game build
(`-DM68K_DEFER`, src/platform/m68k_rt.c) links; the file is rewritten only when
its text changes, so make relinks only for a different set.

This module imports nothing from the m68k package, so it also runs as a
script from its own directory.
"""

import argparse
import json
import os
import re
import sys

LINE_RE = re.compile(r"[0-9A-F]{6}")
REFUSED_EXIT_KINDS = frozenset({"rte", "rtr", "trap", "stop"})


class DeferralError(ValueError):
    pass


def parse_set(text, origin):
    addresses = []
    if text and not text.endswith("\n"):
        raise DeferralError("%s: the last line has no LF" % origin)
    for number, line in enumerate(text.split("\n")[:-1], 1):
        if not LINE_RE.fullmatch(line):
            raise DeferralError(
                "%s:%d: want six uppercase hex digits, got %r"
                % (origin, number, line)
            )
        address = int(line, 16)
        if addresses and address <= addresses[-1]:
            raise DeferralError(
                "%s:%d: %06X does not ascend" % (origin, number, address)
            )
        addresses.append(address)
    return addresses


def read_set(path):
    with open(path, "r", encoding="ascii", newline="") as handle:
        return parse_set(handle.read(), path)


def format_set(addresses):
    return "".join("%06X\n" % address for address in sorted(addresses))


def check(functions, addresses, sync_points=()):
    """Raise DeferralError unless every address may be deferred.

    `functions` is the list of function objects of functions.json, and
    `sync_points` maps each declared sync point of a replacement to its
    function.  The production game has no run-time deferral: a replaced
    function's deferred addresses are deferred only because its hand-written
    body has no sync point there.  So an address must belong to exactly one
    function, and nothing but straight-line code of that function may reach
    it: never a function-table entry (a call, jump, resume or interrupt-vector
    target) and never the return point of an interrupt accepted inside an SR
    write.
    """
    owners = {}
    instructions = {}
    entries = set()
    after_sr_write = {}
    for function in functions:
        entry = function["address"]
        entries.add(entry)
        writers = set()
        for insn in function["instructions"]:
            owners.setdefault(insn["address"], []).append(function)
            instructions[insn["address"]] = insn
            if insn["writes_sr"]:
                writers.add(insn["address"])
        for edge in function["edges"]:
            if edge["kind"] == "fall" and edge["from"] in writers:
                after_sr_write[edge["to"]] = edge["from"]
    refused_sites = {
        exit_item["site"]: exit_item["kind"]
        for function in functions
        for exit_item in function["exits"]
        if exit_item["kind"] in REFUSED_EXIT_KINDS
    }
    sync_points = dict(sync_points)
    for address in addresses:
        found = owners.get(address)
        if not found:
            raise DeferralError(
                "%06X is not an instruction start of any translated function"
                % address
            )
        if len(found) > 1:
            raise DeferralError(
                "%06X is shared by functions %s; a deferred address needs one "
                "owner" % (address, ", ".join(
                    "%06X" % item["address"] for item in found
                ))
            )
        owner = found[0]
        if address in entries:
            raise DeferralError(
                "%06X is a function table entry (a resume target); an entry "
                "is never deferred" % address
            )
        if owner["ram"]:
            raise DeferralError(
                "%06X is in the RAM-segment function %06X; deferral there is "
                "not supported" % (address, owner["address"])
            )
        if address in sync_points:
            raise DeferralError(
                "%06X is a declared sync point of replacement %06X"
                % (address, sync_points[address])
            )
        insn = instructions[address]
        if insn["hardware"] == "yes":
            raise DeferralError(
                "%06X accesses hardware; a hardware access is a sync point"
                % address
            )
        if insn["writes_sr"]:
            raise DeferralError(
                "%06X writes SR; an SR write is a sync point" % address
            )
        if address in refused_sites:
            raise DeferralError(
                "%06X is %s; it is never deferred"
                % (address, refused_sites[address].upper())
            )
        if address in after_sr_write:
            raise DeferralError(
                "%06X follows the SR write at %06X, so an interrupt accepted "
                "inside that write returns there; it is never deferred"
                % (address, after_sr_write[address])
            )


def read_sync_points(replacements_path):
    points = {}
    if not replacements_path:
        return points
    with open(replacements_path, "r", encoding="utf-8") as handle:
        for line in handle:
            fields = line.split()
            if len(fields) != 3 or fields[0].startswith("#"):
                continue
            entry = int(fields[0], 16) & 0xFFFFFF
            text = fields[2][len("sync="):]
            for item in filter(None, text.split(",")):
                points[int(item, 16) & 0xFFFFFF] = entry
    return points


def table_source(addresses):
    lines = [
        "#include <stdint.h>",
        "",
        "const unsigned m68k_defer_len = %du;" % len(addresses),
    ]
    if addresses:
        lines.append("const uint32_t m68k_defer_set[] = {")
        lines.extend("  0x%06Xu," % address for address in addresses)
        lines.append("};")
    else:
        lines.append("const uint32_t m68k_defer_set[1] = {0};")
    return "\n".join(lines) + "\n"


def write_if_changed(path, text):
    try:
        with open(path, "r", encoding="ascii") as handle:
            if handle.read() == text:
                return False
    except FileNotFoundError:
        pass
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    temporary = path + ".tmp"
    with open(temporary, "w", encoding="ascii", newline="\n") as handle:
        handle.write(text)
    os.replace(temporary, path)
    return True


def command_table(args):
    with open(args.functions, "r", encoding="utf-8") as handle:
        functions = json.load(handle)["functions"]
    addresses = read_set(args.set)
    check(functions, addresses, read_sync_points(args.replacements))
    write_if_changed(args.out, table_source(addresses))
    if args.copy:
        write_if_changed(args.copy, format_set(addresses))
    return 0


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    table = sub.add_parser("table")
    table.add_argument("--functions", required=True)
    table.add_argument("--replacements")
    table.add_argument("--set", required=True)
    table.add_argument("--out", required=True)
    table.add_argument("--copy")
    args = parser.parse_args(argv)
    try:
        return command_table(args)
    except (OSError, ValueError, KeyError) as error:
        print("FAIL: deferral %s" % error)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
