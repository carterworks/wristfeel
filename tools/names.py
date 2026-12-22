#!/usr/bin/env python3
"""Print build/gen/names.h: the names in db/names as C macros and accessors."""

import re
import sys
from itertools import pairwise
from pathlib import Path

DB = Path(__file__).resolve().parent.parent / "db" / "names"
NAME = re.compile(r"^(?!fn_|ram_)[a-z][a-z0-9_]*(?<!_read)(?<!_write)(?<!_addr)(?<!_size)$")
EVIDENCE_ADDRESS = re.compile(r"\b[0-9A-Fa-f]{6}\b")
ACCESS = {
    1: ("uint8_t", "rd8", "wr8"),
    2: ("uint16_t", "rd16", "wr16"),
    4: ("uint32_t", "rd32", "wr32"),
}

errors = []
owners = {}


def rows(filename, columns):
    for number, line in enumerate((DB / filename).read_text().splitlines(), 1):
        where = "db/names/%s:%d" % (filename, number)
        fields = line.split(None, columns - 1)
        if len(fields) == 2 and fields[0] == "struct":
            yield where, fields
        elif len(fields) != columns:
            errors.append("%s: expected %d fields" % (where, columns))
        elif not EVIDENCE_ADDRESS.search(fields[-1]):
            errors.append("%s: the evidence names no 6-digit address" % where)
        else:
            yield where, fields[:-1]


def check_name(where, name):
    if not NAME.match(name):
        errors.append("%s: bad name '%s'" % (where, name))


def claim(where, identifier):
    other = owners.setdefault(identifier, where)
    if other != where:
        errors.append("%s: '%s' is already defined by %s" % (where, identifier, other))


def define(where, identifier, value):
    claim(where, identifier)
    return "#define %s %s" % (identifier, value)


def check_overlaps(items):
    items = sorted(items)
    for (group, start, size, _), (next_group, next_start, _, where) in pairwise(items):
        if group == next_group and next_start < start + size:
            errors.append("%s: overlaps the entry before it" % where)


def parse_size(text):
    """Return (bytes, element count or None) of "N", "COUNT*N" or "-"."""
    if text == "-":
        return None, None
    count, star, element = text.partition("*")
    return (int(count) * int(element), int(count)) if star else (int(count), None)


def accessors(where, name, size, parameter, address):
    ctype, read, write = ACCESS[size]
    claim(where, name + "_read")
    claim(where, name + "_write")
    comma = parameter + ", " if parameter else ""
    return [
        "static inline %s %s_read(%s) { return %s(%s); }" % (ctype, name, parameter or "void", read, address),
        "static inline void %s_write(%s%s value) { %s(%s, value); }" % (name, comma, ctype, write, address),
    ]


def variables():
    ram = [(where, "", *fields) for where, fields in rows("ram.txt", 4)]
    overlays = [(where, *fields) for where, fields in rows("overlays.txt", 5)]
    extents = []
    for where, group, address, size, name in ram + overlays:
        check_name(where, name)
        size, _ = parse_size(size)
        extents.append((group, int(address, 16), size, where))
        yield define(where, name, "0x%su" % address)
        yield define(where, name + "_size", "%du" % size)
        if size in ACCESS:
            yield from accessors(where, name, size, "", name)
    check_overlaps(extents)


def functions():
    for where, (address, name) in rows("functions.txt", 3):
        check_name(where, name)
        yield "void fn_%s(struct cpu *c);" % address
        yield define(where, name, "fn_" + address)
        yield define(where, name + "_addr", "0x%su" % address)


def structures():
    ends = {}
    extents = []
    for where, fields in rows("structs.txt", 6):
        if fields[0] == "struct":
            check_name(where, fields[1])
            ends[fields[1]] = 0
            continue
        _, struct, offset, size_text, name = fields
        check_name(where, name)
        if struct not in ends:
            errors.append("%s: unknown struct '%s'" % (where, struct))
            continue
        offset = int(offset, 0)
        size, count = parse_size(size_text)
        extents.append((struct, offset, size, where))
        ends[struct] = max(ends[struct], offset + size)
        macro = "%s_%s" % (struct, name)
        yield define(where, macro, "0x%02X" % offset)
        if size in ACCESS and count is None:
            yield from accessors(where, macro, size, "uint32_t base", "base + (uint32_t)%s" % macro)
    for struct, end in ends.items():
        yield define("struct " + struct, struct + "_size", "0x%X" % end)
    check_overlaps(extents)


def rom_symbols():
    for where, (address, _, size, name) in rows("rom.txt", 5):
        check_name(where, name)
        size, count = parse_size(size)
        yield define(where, name, "0x%su" % address)
        if size is not None:
            yield define(where, name + "_size", "%du" % size)
        if count is not None:
            yield define(where, name + "_count", "%du" % count)


def main():
    lines = [
        "#ifndef RISTAR_NAMES_H",
        "#define RISTAR_NAMES_H",
        "#include <stdint.h>",
        '#include "m68k.h"',
        '#include "bus.h"',
        *variables(),
        *functions(),
        *structures(),
        *rom_symbols(),
        "#endif",
    ]
    if errors:
        sys.exit("\n".join(errors))
    print("\n".join(lines))


if __name__ == "__main__":
    main()
