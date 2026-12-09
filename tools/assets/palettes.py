#!/usr/bin/env python3
"""Extract every palette the Ristar ROM hands to the VDP colour RAM.

Mega Drive colour format
------------------------
A colour is one big-endian 16-bit word.  Only twelve bits are meaningful:
``0000 BBB0 GGG0 RRR0``.  The three bits of each channel are the value 0..7,
and bit 0 is not connected.  This tool converts with ``channel * 255 // 7`` so
0 maps to 0 and 7 maps to 255 exactly.  A file holds one 16-colour palette
(one CRAM row) as RGB triples plus the original Mega Drive words.

Where the palettes come from
----------------------------
The upload routines are in the vertical-interrupt handlers, not in ordinary
callers:

===========  ==========================================================
routine      upload
===========  ==========================================================
``00E2A0``   ``00E37E`` 16 colours to CRAM 0, then ``00E3BE`` 16 to CRAM 16
``00E30E``   ``00E3DE`` 48 colours to CRAM 0
``00E250``   ``00E3FE`` 16 colours to CRAM 16 (a copy of ``00E3DE``+0x20)
``00E142``   ``FFFFFA00`` 64 colours to CRAM 0; the staging buffer is filled
             by ``011AB0`` (``009CD6`` + index*128) or ``00959C``/``012036``
             (``009FF6``/``00A076``)
===========  ==========================================================

Beyond the fixed tables the ROM has banks of 16-colour rows, each indexed by
a byte the game keeps in work RAM, and the level object scripts carry
palette commands.  The level loader has its own table at ``00F594`` (six
32-colour entries indexed by ``(E500 - 0x24) / 2``), a 16-colour row at
``00F574`` and a 64-colour screen palette at ``00F358``.  A script command is ``50 00`` followed by two 32-bit
pointers, an optional ``54 xx`` CRAM-row selector and ``58 F0 00 00`` fade
parameters; the two pointers are the start and end palettes of a 16-colour
cross-fade (routine ``05556E``).  The command's second pointer is the palette
the scene ends on, so these are the per-level/act palettes.

Nothing is written outside the output directory; the default is
``build/assets/palettes``, which is gitignored.
"""

import argparse
import json
import os
import sys

COLOUR_COUNT = 16
SCRIPT_FIRST = 0x50000
SCRIPT_LAST = 0x70000


class PaletteError(Exception):
    pass


def md_to_rgb(word):
    red = (word >> 1) & 7
    green = (word >> 5) & 7
    blue = (word >> 9) & 7
    return [red * 255 // 7, green * 255 // 7, blue * 255 // 7]


def read_words(rom, address, count):
    if address < 0 or address + 2 * count > len(rom):
        raise PaletteError("palette %06X runs past the ROM" % address)
    return [
        (rom[address + 2 * index] << 8) | rom[address + 2 * index + 1]
        for index in range(count)
    ]


def is_palette(rom, address, count):
    if address < 0 or address + 2 * count > len(rom):
        return False
    for index in range(count):
        word = (rom[address + 2 * index] << 8) | rom[address + 2 * index + 1]
        if word & 0xF000:
            return False
    return True


FIXED = [
    {
        "address": 0x00E37E,
        "colors": 16,
        "name": "ui_palette_row0",
        "evidence": "0x00E2A0 lea 0x00E37E, 8 move.l to CRAM 0",
    },
    {
        "address": 0x00E39E,
        "colors": 16,
        "name": "palette_between_ui_halves",
        "evidence": "palette-shaped data between the two halves 0x00E2A0 loads; no reference found",
    },
    {
        "address": 0x00E3BE,
        "colors": 16,
        "name": "ui_palette_row1",
        "evidence": "0x00E2A0 lea 0x00E3BE, 8 move.l to CRAM 0x20",
    },
    {
        "address": 0x00E3DE,
        "colors": 48,
        "name": "title_palette",
        "evidence": "0x00E30E lea 0x00E3DE, 24 move.l to CRAM 0",
    },
    {
        "address": 0x00E3FE,
        "colors": 16,
        "name": "title_overlay_row1",
        "evidence": "0x00E250 lea 0x00E3FE, 8 move.l to CRAM 0x20; bytes equal 0x00E3DE+0x20",
    },
    {
        "address": 0x009FF6,
        "colors": 32,
        "name": "effect_palette_a",
        "evidence": "0x00959C copies 128 bytes to 0xFFFFFA00, 0x00E142 uploads",
    },
    {
        "address": 0x00A076,
        "colors": 32,
        "name": "effect_palette_b",
        "evidence": "0x012036 copies 64 bytes to 0xFFFFFA00 when flag 0xE695 is set",
    },
    {
        "address": 0x0011C34,
        "colors": 16,
        "name": "special_palette_11C34",
        "evidence": "0x011C0A/0x011C18 copy it to 0xFFFFEF60 and 0xFFFFEFE0",
    },
    {
        "address": 0x0003104,
        "colors": 16,
        "name": "special_palette_3104",
        "evidence": "0x011C5C/0x011C68 copy it to 0xFFFFEFE0",
    },
    {
        "address": 0x00F338,
        "colors": 16,
        "name": "palette_F338",
        "evidence": "palette-shaped data immediately before the 0x00F358 screen "
                    "palette; no reference found",
    },
    {
        "address": 0x00F358,
        "colors": 64,
        "name": "screen_palette_F358",
        "evidence": "0x00F240 lea 0x00F358, 0x3F move.w to 0xFFFFFA00, "
                    "then selects the 0x00E142 uploader",
    },
    {
        "address": 0x00F574,
        "colors": 16,
        "name": "level_palette_row3",
        "evidence": "0x00F4C2 copies 16 words to 0xFFFFEF60 (CRAM row 3) "
                    "after the level-number table lookup",
    },
]


BANKS = [
    {
        "address": 0x009CD6,
        "count": 35,
        "colors": 16,
        "stride": 0x20,
        "name": "screen_palette_bank",
        "evidence": "0x011AB0 sets a0 = 0x009CD6 + index*128 (four rows); "
                    "0x00925C loads rows 0-3, 0x009300 rows 4-7, ...",
    },
    {
        "address": 0x010DAA,
        "count": 6,
        "colors": 16,
        "stride": 0x20,
        "name": "portrait_palette_bank_a",
        "evidence": "0x010D66 sets a0 = 0x010DAA + index*32; index 0..5",
    },
    {
        "address": 0x010E6A,
        "count": 6,
        "colors": 16,
        "stride": 0x20,
        "name": "portrait_palette_bank_b",
        "evidence": "0x010D76 sets a0 = 0x010E6A + index*32; index 0..5",
    },
    {
        "address": 0x01102E,
        "count": 10,
        "colors": 16,
        "stride": 0x20,
        "name": "character_palette_bank",
        "evidence": "0x010F86 sets a0 = 0x01102E + index*32; index 0..9",
    },
    {
        "address": 0x01116E,
        "count": 8,
        "colors": 16,
        "stride": 0x20,
        "name": "character_palette_bank_alt",
        "evidence": "0x010FF0 sets a0 = 0x01116E + index*32; index table 0x01101C",
    },
    {
        "address": 0x0112B4,
        "count": 5,
        "colors": 32,
        "stride": 0x40,
        "name": "two_row_palette_bank",
        "evidence": "0x01128C sets a0 = 0x0112B4 + index*64; index table 0x0112AC",
    },
    {
        "address": 0x00F594,
        "count": 6,
        "colors": 32,
        "stride": 0x40,
        "name": "level_palette_table",
        "evidence": "0x00F50C: index = (E500 - 0x24) / 2, a1 = 0x00F594 + "
                    "index*64, 0x20 words to 0xFFFFEF00; E500 comes from the "
                    "level table 0x00F3D8",
    },
]


def fixed_entries(rom):
    entries = []
    for item in FIXED:
        count = item["colors"]
        words = read_words(rom, item["address"], count)
        for index in range(0, count // COLOUR_COUNT):
            entries.append({
                "address": item["address"] + index * 2 * COLOUR_COUNT,
                "name": "%s_%d" % (item["name"], index),
                "table": item["address"],
                "index": index,
                "colors": words[index * COLOUR_COUNT:(index + 1) * COLOUR_COUNT],
                "evidence": item["evidence"],
            })
    return entries


def bank_entries(rom):
    entries = []
    for bank in BANKS:
        for index in range(bank["count"]):
            address = bank["address"] + index * bank["stride"]
            words = read_words(rom, address, bank["colors"])
            parts = bank["colors"] // COLOUR_COUNT
            for part in range(parts):
                entries.append({
                    "address": address + part * 2 * COLOUR_COUNT,
                    "name": "%s_%02d%s" % (
                        bank["name"], index,
                        "" if parts == 1 else chr(ord("a") + part),
                    ),
                    "table": bank["address"],
                    "index": index,
                    "colors": words[
                        part * COLOUR_COUNT:(part + 1) * COLOUR_COUNT
                    ],
                    "evidence": bank["evidence"],
                })
    return entries


def script_commands(rom):
    commands = []
    for address in range(SCRIPT_FIRST, min(SCRIPT_LAST, len(rom) - 12)):
        if rom[address] != 0x50 or rom[address + 1] != 0x00:
            continue
        first = int.from_bytes(rom[address + 2:address + 6], "big")
        second = int.from_bytes(rom[address + 6:address + 10], "big")
        if not is_palette(rom, first, COLOUR_COUNT):
            continue
        if not is_palette(rom, second, COLOUR_COUNT):
            continue
        tail = rom[address + 10]
        if tail not in (0x54, 0x58):
            continue
        row = None
        if tail == 0x54:
            row = (rom[address + 11] & 0x60) >> 5
        commands.append({
            "address": address,
            "first": first,
            "second": second,
            "row": row,
        })
    return commands


def script_entries(rom):
    entries = []
    seen = set()
    for command in script_commands(rom):
        for pointer in (command["first"], command["second"]):
            if pointer in seen:
                continue
            seen.add(pointer)
            words = read_words(rom, pointer, COLOUR_COUNT)
            if not any(words):
                name = "fade_from_black"
            else:
                name = "script_palette_%06X" % pointer
            entries.append({
                "address": pointer,
                "name": name,
                "table": "script",
                "index": command["address"],
                "colors": words,
                "evidence": "palette command 0x%06X, CRAM row %s"
                            % (command["address"],
                               "-" if command["row"] is None
                               else command["row"]),
            })
    return entries


def slug(name):
    return "".join(
        character if character.isalnum() or character in "_-" else "_"
        for character in name
    )


def swatch_sheet(entries, path, swatch=32, gap=4):
    import png

    columns = COLOUR_COUNT
    width = columns * swatch
    height = len(entries) * (swatch + gap)
    image = bytearray(width * height * 3)
    background = bytes((32, 32, 32))
    for offset in range(0, len(image), 3):
        image[offset:offset + 3] = background
    for row, entry in enumerate(entries):
        top = row * (swatch + gap)
        for column, word in enumerate(entry["colors"]):
            red, green, blue = md_to_rgb(word)
            colour = bytes((red, green, blue))
            left = column * swatch
            for y in range(swatch):
                start = ((top + y) * width + left) * 3
                image[start:start + swatch * 3] = colour * swatch
    png.write_rgb(path, width, height, bytes(image))


def main(argv):
    parser = argparse.ArgumentParser(
        description="extract the Ristar palettes and write a swatch sheet"
    )
    parser.add_argument("--rom", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
    except OSError as error:
        print("palettes: error: %s" % error, file=sys.stderr)
        return 1

    try:
        entries = fixed_entries(rom) + bank_entries(rom) + script_entries(rom)
    except PaletteError as error:
        print("palettes: error: %s" % error, file=sys.stderr)
        return 1

    os.makedirs(args.out, exist_ok=True)
    for name in os.listdir(args.out):
        if (name.startswith("palette_") and name.endswith(".json")) \
                or name == "swatches.png":
            os.remove(os.path.join(args.out, name))
    index = []
    for position, entry in enumerate(entries):
        filename = "palette_%06X_%s.json" % (entry["address"], slug(entry["name"]))
        document = {
            "address": "0x%06x" % entry["address"],
            "name": entry["name"],
            "table": ("0x%06x" % entry["table"]
                      if isinstance(entry["table"], int) else entry["table"]),
            "index": entry["index"],
            "color_count": len(entry["colors"]),
            "conversion": "MD 0000BBB0GGG0RRR0; channel*255//7",
            "md_colors": ["0x%04x" % word for word in entry["colors"]],
            "colors": [md_to_rgb(word) for word in entry["colors"]],
            "evidence": entry["evidence"],
        }
        with open(os.path.join(args.out, filename), "w", encoding="utf-8") as handle:
            json.dump(document, handle, indent=2)
            handle.write("\n")
        index.append({
            "position": position,
            "file": filename,
            "address": document["address"],
            "name": entry["name"],
            "table": document["table"],
            "index": entry["index"],
            "color_count": document["color_count"],
        })

    swatch_sheet(entries, os.path.join(args.out, "swatches.png"))
    with open(os.path.join(args.out, "index.json"), "w", encoding="utf-8") as handle:
        json.dump({
            "conversion": "MD 0000BBB0GGG0RRR0, channel*255//7",
            "count": len(entries),
            "entries": index,
        }, handle, indent=2)
        handle.write("\n")
    print("palettes=%d swatches=%s" % (
        len(entries), os.path.join(args.out, "swatches.png")))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
