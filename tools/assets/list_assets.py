#!/usr/bin/env python3
"""Enumerate the Ristar asset blobs reachable from the game's loader.

The sources are the static addresses passed to the decompressors at their
call sites, and the pointer tables the callers index.  A table's length is the
longest prefix of entries that decodes; the next entry is data of another
kind, so every listed entry is a blob the game can ask for.

Format names and the decoders are in tools/assets/decompress.py.
"""

import argparse
import hashlib
import json
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import decompress

MAX_TABLE_ENTRIES = 256


class Source:
    def __init__(self, address, reference):
        self.address = address
        self.reference = reference


class Table:
    def __init__(self, base, stride, field, format_name, reference,
                 word_offset=False, word_extra=0, count=None):
        self.base = base
        self.stride = stride
        self.field = field
        self.format_name = format_name
        self.reference = reference
        self.word_offset = word_offset
        self.word_extra = word_extra
        self.count = count


STATIC_SPAN_SOURCES = [
    Source(0x8E678, "jsr 0x004916 at 0x00E7DC, map stream"),
    Source(0x1E30B6, "jsr 0x004916 at 0x00F21E, map stream"),
    Source(0x1E78B2, "jsr 0x004916 at 0x00F234, map stream"),
    Source(0x1ED42E, "jsr 0x004916 at 0x009954, map stream"),
]


STATIC_SOURCES = [
    Source(0x1FE8AC, "jsr 0x004BBE at 0x007E46, 0x00EF52, 0x06200C"),
    Source(0x1FE34E, "jsr 0x004BBE at 0x007E76, 0x007F14, 0x007F8E, "
                    "0x00F03A, 0x061F60"),
    Source(0x1FE000, "jsr 0x004BBE at 0x00EFC6, 0x061EB0"),
    Source(0x178032, "jsr 0x004BBE at 0x00990C"),
    Source(0x924C6, "jsr 0x004BBE at 0x056850"),
    Source(0x927D8, "jsr 0x004BBE at 0x0569E0"),
    Source(0x66A52, "jsr 0x004BBE at 0x056B0A"),
    Source(0x6BF1C, "jsr 0x004BBE at 0x0550B4, 0x055216"),
    Source(0x129162, "jsr 0x004BBE at 0x01411A"),
    Source(0x8A96, "jsr 0x004BBE at 0x008A8C (code for FF9000)"),
    Source(0x92BB6, "deferred start 0x004C24 at 0x052214"),
]

TABLES = [
    Table(0x163726, 4, 0, "enigma",
          "level tile set table, indexed by RAM[E500] at 0x00886E, 0x00F54E"),
    Table(0x1856B4, 4, 0, "enigma",
          "level tile set table, indexed by RAM[E500] at 0x0088D0, 0x009CC6"),
    Table(0x7FA0E, 4, 0, "enigma",
          "level table, indexed by RAM[E500] at 0x054EFA"),
    Table(0x7FA36, 4, 0, "enigma",
          "level table, indexed by RAM[E500] at 0x054F1A"),
    Table(0x11C5AC, 8, 0, "enigma",
          "8-byte records, indexed by RAM[E500] at 0x013FBA and 0x013FEA"),
    Table(0x64000, 8, 0, "enigma",
          "8-byte records, indexed by RAM[E500] at 0x054F5E and 0x054F84"),
    Table(0x1290B2, 4, 0, "enigma",
          "level table, first two entries used at 0x01408C; later entries "
          "are another data kind"),
    Table(0x52A, 2, 0, "enigma",
          "word offsets relative to 0x52A; source is 0x52A + offset + 2, "
          "used at 0x00EE86 and 0x042BE4", word_offset=True, word_extra=2),
    Table(0x8A418, 4, 0, "enigma",
          "4-byte records, word offset relative to 0x8A418; used by the "
          "deferred start 0x004C24 at 0x055E68", word_offset=True),
    Table(0x188ED8, 2, 0, "enigma",
          "word offsets relative to 0x188ED8, indexed by RAM[E500] and "
          "tail-called at 0x013F7A", word_offset=True),
    Table(0x18940A, 2, 0, "enigma",
          "word offsets relative to 0x18940A, indexed by RAM[E500] and "
          "tail-called at 0x013F96", word_offset=True),
    Table(0xE886, 4, 0, "span",
          "title screen map table, indexed by RAM[E57D]/3 at 0x00E848",
          count=7),
    Table(0xF2C6, 4, 0, "span",
          "level map table, indexed by RAM[E57D]-0x28 at 0x00F1AA, 0x056EBA",
          count=14),
]


def table_source(rom, table, index):
    offset = table.base + table.stride * index + table.field
    if table.word_offset:
        if offset + 2 > len(rom):
            return None
        relative = struct.unpack_from(">h", rom, offset)[0]
        source = (table.base + relative + table.word_extra) & 0xFFFFFF
    else:
        if offset + 4 > len(rom):
            return None
        source = struct.unpack_from(">I", rom, offset)[0]
    if source <= 0 or source >= len(rom):
        return None
    return source


def add_blob(blobs, rom, format_name, source, reference):
    try:
        result = decompress.decode(rom, format_name, source)
    except decompress.AssetError:
        return False
    digest = hashlib.sha1(result["data"]).hexdigest()
    key = (format_name, digest)
    item = blobs.get(key)
    if item is None:
        item = {
            "address": source,
            "format": format_name,
            "compressed": result["compressed"],
            "unpacked": result["unpacked"],
            "sha1": digest,
            "data": result["data"],
            "references": [],
        }
        blobs[key] = item
    item["references"].append(reference)
    return True


def enumerate_assets(rom):
    blobs = {}
    for source in STATIC_SOURCES:
        add_blob(blobs, rom, "enigma", source.address, source.reference)
    for source in STATIC_SPAN_SOURCES:
        add_blob(blobs, rom, "span", source.address, source.reference)
    for table in TABLES:
        limit = table.count if table.count is not None else MAX_TABLE_ENTRIES
        for index in range(limit):
            source = table_source(rom, table, index)
            if source is None:
                break
            reference = "%s[%d] %s" % (
                _hex(table.base), index, table.reference
            )
            if not add_blob(blobs, rom, table.format_name, source, reference):
                break
    items = list(blobs.values())
    items.sort(key=lambda item: (item["format"], item["address"]))
    return items


def _hex(value):
    return "%06X" % value


def format_table(items, show_all):
    rows = []
    if show_all:
        for item in items:
            for reference in item["references"]:
                rows.append((
                    item["address"], item["format"], item["compressed"],
                    item["unpacked"], 1, reference,
                ))
    else:
        for item in items:
            rows.append((
                item["address"], item["format"], item["compressed"],
                item["unpacked"], len(item["references"]),
                item["references"][0],
            ))
    rows.sort(key=lambda row: (row[1], row[0], row[5]))
    return rows


def main(argv):
    parser = argparse.ArgumentParser(
        description="list the Ristar asset blobs and their sizes"
    )
    parser.add_argument("--rom", required=True)
    parser.add_argument("--all", action="store_true",
                        help="list every reference, not one row per blob")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
        items = enumerate_assets(rom)
    except OSError as error:
        print("list_assets: error: %s" % error, file=sys.stderr)
        return 1

    if args.json:
        document = [
            {
                "address": item["address"],
                "format": item["format"],
                "compressed": item["compressed"],
                "unpacked": item["unpacked"],
                "sha1": item["sha1"],
                "references": item["references"],
            }
            for item in items
        ]
        print(json.dumps(document, indent=2))
        return 0

    for row in format_table(items, args.all):
        print(
            "%06X %-6s compressed=%-6d unpacked=%-6d refs=%-3d %s"
            % row
        )
    formats = len({item["format"] for item in items})
    compressed = sum(item["compressed"] for item in items)
    unpacked = sum(item["unpacked"] for item in items)
    print(
        "assets: blobs=%d formats=%d compressed=%d unpacked=%d"
        % (len(items), formats, compressed, unpacked)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
