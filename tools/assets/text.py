#!/usr/bin/env python3
"""Decode Ristar's fonts and text string tables.

The game stores text as byte strings.  Which bytes are letters is decided by a
64-byte table per renderer, and the drawing routine maps a character through
that table to a tile index:

* ``0058EE`` builds a text object.  The object stores a display list in a work
  RAM buffer: a word ``0002``, a byte with the entry count minus one, a zero
  byte, then one six-byte entry per drawn character (word entry, word glyph
  index, byte x, zero).  The glyph index is ``map[char-0x20]`` doubled, or
  quadrupled when flag bit 2 is set.  A byte ``0xFF`` ends the string; any
  other byte with bit 7 set starts a new line by adding ``0x900`` (or
  ``0x1200`` with flag bit 0) to the entry word.
* ``005A30`` copies font tiles straight to VRAM.  ``a1`` is the decompressed
  font in work RAM, ``a2`` the string, ``d6`` a size code that scales the tile
  index by 1, 2 or 4.  Any byte with bit 7 set ends the string.
* ``005D3A`` writes a string into a tilemap.  ``d0`` is the VRAM address,
  ``d1`` a tilemap attribute base, ``a1`` the string and ``FFFFEA34`` the
  address step for a new line.  ``0xFF`` ends, ``0xFE`` is a new line,
  ``0xFD n`` writes ``n+1`` blanks and ``0xFC xx`` changes the tilemap
  attribute bits.  It was never executed by a recorded movie (see the note).

The string tables are offset tables (word offsets from the table base), page
tables (count minus one followed by long pointers) or inline strings after a
20-byte text-object descriptor.  Every address below was read from the code
that loads it; the extractor writes only under ``build/assets/text/``.
"""

import argparse
import hashlib
import json
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import decompress
import png
import tiles

TILE_BYTES = tiles.TILE_BYTES

FONTS = [
    {
        "address": 0x001FE000,
        "name": "ascii_font",
        "tiles": 42,
        "palette": "rom",
        "palette_address": 0x00E37E,
        "loaded_by": [
            {"routine": 0x0061E98, "argument": "d1", "tile_base": 0x3F0},
            {"routine": 0x000EFBA, "argument": "", "tile_base": 0x2C0},
        ],
        "evidence": "0x61E98 decompresses it and copies it to a tile base given "
                    "in d1; 0x00EFBA decompresses it to FF6500 before the same "
                    "kind of DMA.  In the options movie frame 1150 its bytes "
                    "are at VRAM 0x7E00 (tile 0x3F0).",
    },
    {
        "address": 0x001FE34E,
        "name": "story_font",
        "tiles": 84,
        "tail_tiles": 4,
        "palette": "grey",
        "loaded_by": [
            {"routine": 0x0061E98, "argument": "d2", "tile_base": 0x580},
            {"routine": 0x000F02E, "argument": "", "tile_base": 0x2E8},
        ],
        "evidence": "0x61E98 copies it to the tile base in d2 (call sites pass "
                    "0x580 and 0x780); 0x00F02E decompresses it to FF7000 and "
                    "DMAs it to VRAM 0x5D00 (tile 0x2E8).  In the options movie "
                    "frame 1150 its bytes are at VRAM 0xB000 (tile 0x580).  The glyph map's apostrophe entry (0x2A) is "
                    "drawn at font tile 0x54, one tile past the 84-tile blob, "
                    "so the game also reads the tiles that follow it in VRAM; "
                    "the font range therefore allows four tail tiles.",
    },
    {
        "address": 0x001FE8AC,
        "name": "sega_logo",
        "tiles": 168,
        "palette": "rom",
        "palette_address": 0x00E3DE,
        "loaded_by": [
            {"routine": 0x0061E98, "argument": "d3", "tile_base": 0x41B},
            {"routine": 0x0007E3A, "argument": "", "tile_base": 0x010},
        ],
        "evidence": "0x61E98 copies it to the tile base in d3; 0x007E3A "
                    "decompresses it to FF0000 and DMAs it to VRAM 0x0200 "
                    "(tile 0x10) for the SEGA card.  In the options movie "
                    "frame 1150 its bytes are at VRAM 0x8360 (tile 0x41B); the sheet spells SEGA and holds the large "
                    "letters used at font scale 4.",
    },
]

CHAR_MAP = 0x0059B0
CHAR_WIDTH = 0x0059F0
RENDER_GLYPH_MAP = 0x005DA0
DECIMAL_PLACES = 0x005F60

TEXT_OBJECT_ROUTINE = 0x0058EE
TEXT_DESCRIPTOR_ROUTINE = 0x005B318
TEXT_INLINE_STRING = 0x005B314
FONT_LOAD_ROUTINE = 0x0061E98
TILE_COPY_ROUTINE = 0x005A30
TILEMAP_TEXT_ROUTINE = 0x005D3A
NUMBER_ROUTINE = 0x005E96

TEXT_LINE_STEP = 0xFFEA34

ROUTINES = [
    {"address": TEXT_OBJECT_ROUTINE, "name": "text_object_spawn",
     "arguments": "a1 list head, a2 string, a3 buffer, d5 tile base, d6 flags",
     "role": "decodes a string into a six-byte display list in the buffer"},
    {"address": TEXT_DESCRIPTOR_ROUTINE, "name": "text_object_from_descriptor",
     "arguments": "a4 20-byte descriptor, a2 string",
     "role": "spawns a text object and copies the descriptor fields to it"},
    {"address": TEXT_INLINE_STRING, "name": "text_inline_string",
     "arguments": "a4 descriptor",
     "role": "leaves descriptor+0x14 in a2 for the inline string"},
    {"address": FONT_LOAD_ROUTINE, "name": "font_load",
     "arguments": "d1/d2/d3 tile numbers for 1FE000/1FE34E/1FE8AC",
     "role": "decompresses and uploads the three fonts"},
    {"address": TILE_COPY_ROUTINE, "name": "vram_upload_tiles",
     "arguments": "a1 font in work RAM, a2 string, d6 size code",
     "role": "copies font tiles to the VDP data port per character"},
    {"address": TILEMAP_TEXT_ROUTINE, "name": "text_render_to_vram",
     "arguments": "d0 VRAM address, d1 tilemap base, a1 string",
     "role": "draws a string into a tilemap with FF/FE/FD/FC controls"},
    {"address": NUMBER_ROUTINE, "name": "text_number_render",
     "arguments": "d0 value, d1 tile base, d7 last digit index",
     "role": "writes a decimal number as font tiles"},
]

TITLE_MENU_TABLE = 0x0058138
OPTIONS_MENU_TABLE = 0x00582FC
PASSWORD_TABLE = 0x0058C60
STAGE_NAME_OFFSETS = 0x005C154
AREA_NAME_OFFSETS = 0x005BFB6
STAGE_CODE_OFFSETS = 0x005C2F4
CONTACT_OFFSETS = 0x0060FE4
BOSS_NAME_OFFSETS = 0x00610AE
BOSS_CLEAR_OFFSETS = 0x0061340

TEXT_BANK_START = 0x00050000
TEXT_BANK_END = 0x00062000


class TextError(Exception):
    pass


def u16(rom, address):
    if address < 0 or address + 2 > len(rom):
        raise TextError("word %06X is outside the ROM" % address)
    return struct.unpack_from(">H", rom, address)[0]


def u32(rom, address):
    if address < 0 or address + 4 > len(rom):
        raise TextError("long %06X is outside the ROM" % address)
    return struct.unpack_from(">I", rom, address)[0]


def read_string(rom, address, limit=256):
    """Read bytes up to 0xFF and return (bytes, terminator address)."""
    if not 0 <= address < len(rom):
        raise TextError("string %06X is outside the ROM" % address)
    end = address
    while end < len(rom) and end - address <= limit:
        if rom[end] == 0xFF:
            return bytes(rom[address:end]), end
        end += 1
    raise TextError("string %06X has no 0xFF terminator in %d bytes"
                    % (address, limit))


def read_high_bit_string(rom, address, limit=64):
    """Read bytes up to the first byte with bit 7 set."""
    if not 0 <= address < len(rom):
        raise TextError("string %06X is outside the ROM" % address)
    end = address
    while end < len(rom) and end - address <= limit:
        if rom[end] & 0x80:
            return bytes(rom[address:end]), end
        end += 1
    raise TextError("string %06X has no high-bit terminator" % address)


def escape(data):
    out = []
    for byte in data:
        if byte == 0x5C:
            out.append("\\\\")
        elif byte == 0x0A:
            out.append("\\n")
        elif 0x20 <= byte < 0x7F:
            out.append(chr(byte))
        elif byte == 0xFE:
            out.append("\\n")
        else:
            out.append("<%02X>" % byte)
    return "".join(out)


def font_palette(rom, font):
    if font["palette"] == "rom":
        return tiles.rom_palette(rom, font["palette_address"])
    return tiles.grey_ramp()


def build_fonts(rom, out_dir):
    entries = []
    for font in FONTS:
        data = decompress.decompress_enigma(rom, font["address"])[0]
        if len(data) != font["tiles"] * TILE_BYTES:
            raise TextError("%s: %d bytes is not %d tiles"
                            % (font["name"], len(data), font["tiles"]))
        palette = font_palette(rom, font)
        decoded = tiles.decode_blob(data)
        width, height, pixels = tiles.sheet_image(decoded, palette)
        filename = "font_%06X.png" % font["address"]
        png.write_rgb(os.path.join(out_dir, filename), width, height, pixels)
        entries.append({
            "address": "0x%06x" % font["address"],
            "name": font["name"],
            "tiles": font["tiles"],
            "tail_tiles": font.get("tail_tiles", 0),
            "bytes": len(data),
            "sheet": filename,
            "palette": font["palette"],
            "loaded_by": font["loaded_by"],
            "evidence": font["evidence"],
        })
    return entries


def load_char_map(rom):
    return bytes(rom[CHAR_MAP:CHAR_MAP + 64])


def load_widths(rom):
    return bytes(rom[CHAR_WIDTH:CHAR_WIDTH + 64])


def load_render_map(rom):
    return bytes(rom[RENDER_GLYPH_MAP:RENDER_GLYPH_MAP + 64])


def offset_strings(rom, base, count):
    """Decode a table of word offsets relative to its own base."""
    out = []
    for index in range(count):
        offset = u16(rom, base + 2 * index)
        address = base + offset
        data, terminator = read_string(rom, address)
        out.append({
            "address": address,
            "index": index,
            "offset": offset,
            "text": data,
            "terminator": terminator,
            "terminator_byte": rom[terminator],
        })
    return out


def page_strings(rom, table, kind="leaf"):
    """Decode a page table: word count minus one, then long pointers.

    A leaf resource starts with 0xFFFF and holds the string after it.  A
    password entry starts with the name and a payload word and a message.
    """
    count = u16(rom, table) + 1
    out = []
    for index in range(count):
        pointer = u32(rom, table + 2 + 4 * index)
        if kind == "leaf":
            marker = u16(rom, pointer)
            if marker != 0xFFFF:
                raise TextError("%06X: page entry %d has marker %04X, not FFFF"
                                % (table, index, marker))
            data, terminator = read_string(rom, pointer + 2)
            out.append({
                "address": pointer + 2,
                "index": index,
                "offset": pointer,
                "text": data,
                "terminator": terminator,
                "terminator_byte": 0xFF,
            })
        elif kind == "password":
            name, end = read_high_bit_string(rom, pointer)
            if end + 3 > len(rom):
                raise TextError("%06X: password %d runs past the ROM"
                                % (pointer, index))
            payload = u16(rom, end + 1)
            message, message_end = read_string(rom, end + 3)
            out.append({
                "address": pointer,
                "index": index,
                "offset": pointer,
                "text": name,
                "terminator": end,
                "terminator_byte": rom[end],
                "payload": payload,
                "message": message,
                "message_address": end + 3,
                "message_terminator": message_end,
            })
        else:
            raise TextError("unknown page kind %s" % kind)
    return out, count


def options_group(rom, resource):
    """Decode one options-menu group resource.

    A group is a word, a long pointer to a work-RAM selector byte, then one
    long string pointer per value.  The pointer count ends where the next long
    is no longer a pointer into the text bank.
    """
    word = u16(rom, resource)
    selector = u32(rom, resource + 2)
    pointers = []
    position = resource + 6
    while len(pointers) < 16:
        value = u32(rom, position)
        if not TEXT_BANK_START <= value < TEXT_BANK_END:
            break
        pointers.append(value)
        position += 4
    if len(pointers) < 2:
        raise TextError("%06X: group has %d pointers" % (resource, len(pointers)))
    entries = []
    for index, pointer in enumerate(pointers):
        data, terminator = read_string(rom, pointer)
        entries.append({
            "address": pointer,
            "index": index,
            "offset": pointer,
            "text": data,
            "terminator": terminator,
            "terminator_byte": 0xFF,
        })
    return {
        "resource": resource,
        "word": word,
        "selector": selector,
        "entries": entries,
    }


def page_resources(rom, table, groups=()):
    count = u16(rom, table) + 1
    out = []
    for index in range(count):
        pointer = u32(rom, table + 2 + 4 * index)
        if pointer in groups:
            group = options_group(rom, pointer)
            group["index"] = index
            out.append(group)
            continue
        marker = u16(rom, pointer)
        if marker != 0xFFFF:
            raise TextError("%06X: page entry %d has marker %04X, not FFFF"
                            % (table, index, marker))
        data, terminator = read_string(rom, pointer + 2)
        out.append({
            "address": pointer + 2,
            "index": index,
            "offset": pointer,
            "text": data,
            "terminator": terminator,
            "terminator_byte": 0xFF,
        })
    return out, count


def descriptor_string(rom, descriptor):
    """Return the inline string of a 20-byte text object descriptor."""
    fields = [u16(rom, descriptor + 2 * index) for index in range(10)]
    data, terminator = read_string(rom, descriptor + 20)
    return fields, data, terminator


INLINE_DESCRIPTORS = [
    0x00582E0, 0x0058586, 0x0058C12, 0x005B37E, 0x005BCFE, 0x005BD24,
    0x005BD54, 0x005E7F6, 0x005F2DE, 0x005F300, 0x005FDA6, 0x0060272,
    0x0060A66, 0x0061100, 0x0061134, 0x0061244, 0x00612DE, 0x0061312,
    0x0061422, 0x0061456, 0x005951C, 0x005955C, 0x0059598, 0x00595C8,
    0x0059616, 0x0059662, 0x00596B4, 0x005970E, 0x0059758,
]

PLAIN_STRINGS = [
    {"address": 0x007EBA, "name": "tile_copy", "routine": TILE_COPY_ROUTINE,
     "font": 0x001FE8AC, "tile_base": 0x0000, "scale": 4,
     "evidence": "0x007E5C lea / 0x007E64 jsr 005A30 after 1FE8AC is "
                 "decompressed to FF0000; d6=2 means four tile copies"},
    {"address": 0x007EC4, "name": "tile_copy", "routine": TILE_COPY_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 2,
     "evidence": "0x007E8C lea / 0x007EA2 d6=1 jsr 005A30 after 1FE34E is "
                 "decompressed to FF0000"},
    {"address": 0x007ED0, "name": "tile_copy", "routine": TILE_COPY_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 2,
     "evidence": "second string selected by bit 1 of FFFE05 at 0x007E9C"},
    {"address": 0x007EF4, "name": "tile_copy", "routine": TILE_COPY_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 2,
     "evidence": "0x007FA4 lea / 0x007FAC jsr 005A30 with d6=1"},
    {"address": 0x007F02, "name": "tile_copy", "routine": TILE_COPY_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 2,
     "evidence": "0x007FC2 lea / 0x007FCA jsr 005A30 with d6=1"},
    {"address": 0x00E484, "name": "tilemap", "routine": TILEMAP_TEXT_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 1,
     "evidence": "0x00E44E lea / 0x00E45A jsr 005D3A with d0=C71C, d1=2000"},
    {"address": 0x00E638, "name": "tilemap", "routine": TILEMAP_TEXT_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 1,
     "evidence": "0x00E5DE lea / 0x00E5EA jsr 005D3A with d0=C71E, d1=2000"},
    {"address": 0x00E9E6, "name": "tilemap", "routine": TILEMAP_TEXT_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 1,
     "evidence": "0x00E98E lea / 0x00E99A jsr 005D3A with d0=C720, d1=2000"},
    {"address": 0x00EACC, "name": "tilemap", "routine": TILEMAP_TEXT_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 1,
     "evidence": "0x00EB1A lea / 0x00EB26 jsr 005D3A with d0=C71C, d1=2000"},
    {"address": 0x00EC3A, "name": "tilemap", "routine": TILEMAP_TEXT_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 1,
     "evidence": "0x00EC22 lea / tail jmp 005D3A with d0=C71C, d1=2000"},
    {"address": 0x0560FE, "name": "tilemap", "routine": TILEMAP_TEXT_ROUTINE,
     "font": 0x001FE34E, "tile_base": 0x0000, "scale": 1,
     "evidence": "0x05601A lea / 0x056026 jsr 005D3A with d0=C71C, d1=2000"},
]

OFFSET_TABLES = [
    {
        "name": "stage_names",
        "table": STAGE_NAME_OFFSETS,
        "base": STAGE_NAME_OFFSETS,
        "count": 21,
        "consumer": 0x005BEEA,
        "font": 0x001FE8AC,
        "tile_base": 0x003B,
        "scale": 4,
        "evidence": "21 word offsets at 0x5C154; 0x5BEEA adds the offset to "
                    "the table base and calls the text-object spawn.  The "
                    "descriptor at 0x5BF8E has tile base 0x603B and flags 5, "
                    "so the glyph index is multiplied by four; 1FE8AC (168 "
                    "tiles) is the only font large enough and its scale-4 "
                    "form is the one the stage card uses.",
    },
    {
        "name": "area_names",
        "table": AREA_NAME_OFFSETS,
        "base": AREA_NAME_OFFSETS,
        "count": 18,
        "consumer": 0x005BEE0,
        "font": 0x001FE8AC,
        "tile_base": 0x003B,
        "scale": 4,
        "evidence": "18 word offsets at 0x5BFB6 (entry 18 would point into "
                    "the 0x5C154 table); 0x5BEE0 adds the offset and 0x5BEF2 "
                    "calls the descriptor at 0x5BF8E, tile base 0x603B, "
                    "flags 5.",
    },
    {
        "name": "stage_codes",
        "table": STAGE_CODE_OFFSETS,
        "base": STAGE_CODE_OFFSETS,
        "count": 12,
        "consumer": 0x005BF0E,
        "font": 0x001FE8AC,
        "tile_base": 0x003B,
        "scale": 4,
        "evidence": "12 word offsets at 0x5C2F4; 0x5BF16 adds the offset and "
                    "0x5BF28 calls the descriptor at 0x5C2CC (tile 0x603B, "
                    "flags 5).  Entry 12 is not an offset into the string run.",
    },
    {
        "name": "contacts",
        "table": CONTACT_OFFSETS,
        "base": CONTACT_OFFSETS,
        "count": 7,
        "consumer": 0x0060F58,
        "font": 0x001FE34E,
        "tile_base": 0x03F0,
        "scale": 1,
        "evidence": "7 word offsets at 0x60FE4; 0x60F4C adds the offset and "
                    "0x60F58 calls the descriptor at 0x60FD0 (tile 0x6580, "
                    "flags 1).",
    },
    {
        "name": "boss_names",
        "table": BOSS_NAME_OFFSETS,
        "base": BOSS_NAME_OFFSETS,
        "count": 7,
        "consumer": 0x0060F70,
        "font": 0x001FE8AC,
        "tile_base": 0x003B,
        "scale": 4,
        "evidence": "7 word offsets at 0x610AE; 0x60F64 adds the offset and "
                    "0x60F70 calls the descriptor at 0x6109A (tile 0x6080, "
                    "flags 5).",
    },
    {
        "name": "boss_clear",
        "table": BOSS_CLEAR_OFFSETS,
        "base": BOSS_CLEAR_OFFSETS,
        "count": 7,
        "consumer": 0x006128E,
        "font": 0x001FE8AC,
        "tile_base": 0x003B,
        "scale": 4,
        "evidence": "7 word offsets at 0x61340; 0x61282 adds the offset and "
                    "0x6128E calls the descriptor at 0x6132C (tile 0x6580, "
                    "flags 1).",
    },
]


def descriptor_font(fields):
    tile_base = fields[1]
    flags = fields[2]
    low = tile_base & 0x7FF
    scale = 4 if flags & 4 else (2 if flags else 1)
    known = {
        0x3F0: 0x001FE000,
        0x580: 0x001FE34E,
        0x780: 0x001FE34E,
        0x41B: 0x001FE8AC,
    }
    font = known.get(low)
    if font is not None:
        evidence = "tile base %04X is where the font is loaded in the running " \
                   "game or in the 0x61E98 call sites" % tile_base
    else:
        font = 0x001FE8AC
        evidence = "tile base %04X has no observed font load; 1FE8AC (168 " \
                   "tiles) is the only blob large enough for scale %d" \
                   % (tile_base, scale)
    return font, scale, evidence


def collect(rom):
    """Return the ordered list of decoded strings and the table descriptions."""
    char_map = load_char_map(rom)
    strings = []
    tables = []

    for spec in OFFSET_TABLES:
        items = offset_strings(rom, spec["base"], spec["count"])
        tables.append({
            "name": spec["name"],
            "kind": "offset_table",
            "table": spec["table"],
            "base": spec["base"],
            "count": spec["count"],
            "consumer": spec["consumer"],
            "font": spec["font"],
            "scale": spec["scale"],
            "tile_base": spec["tile_base"],
            "evidence": spec["evidence"],
        })
        for item in items:
            strings.append({
                "address": item["address"],
                "source": "%s:%d" % (spec["name"], item["index"]),
                "text": item["text"],
                "terminator": item["terminator"],
                "font": spec["font"],
                "scale": spec["scale"],
                "tile_base": spec["tile_base"],
                "char_map": char_map,
                "evidence": spec["evidence"],
            })

    menu = page_resources(rom, TITLE_MENU_TABLE)
    strings_items, count = menu
    tables.append({
        "name": "title_menu",
        "kind": "page_table",
        "table": TITLE_MENU_TABLE,
        "count": count,
        "consumer": 0x0058106,
        "font": 0x001FE000,
        "scale": 1,
        "tile_base": 0x03F0,
        "evidence": "word 1 then two long pointers at 0x5813A/0x5813E; "
                    "0x58106 stores the table in object+0x42 and 0x586BC "
                    "reads pointer[index].  The menu objects pass tile base "
                    "0x43F0 (tile 0x3F0) and 1FE000 is at tile 0x3F0 in the "
                    "frame-1150 state.",
    })
    for item in strings_items:
        strings.append({
            "address": item["address"],
            "source": "title_menu:%d" % item["index"],
            "text": item["text"],
            "terminator": item["terminator"],
            "font": 0x001FE000,
            "scale": 1,
            "tile_base": 0x03F0,
            "char_map": char_map,
            "evidence": "title menu page table 0x58138",
        })

    options, count = page_resources(
        rom, OPTIONS_MENU_TABLE, groups=(0x0058312, 0x0058396))
    tables.append({
        "name": "options_menu",
        "kind": "page_table_with_groups",
        "table": OPTIONS_MENU_TABLE,
        "count": count,
        "consumer": 0x00582B2,
        "font": 0x001FE000,
        "scale": 1,
        "tile_base": 0x03F0,
        "evidence": "word 4 then five long pointers at 0x582FE; 0x582B2 "
                    "stores the table in object+0x42 and 0x586BC walks it.  "
                    "Entries 0 and 1 are groups: word, long pointer to the "
                    "work-RAM selector (0x00FFFE02 and 0x00FFFE01), then the "
                    "value strings.  At options frame 1300 RAM FFFE02 is 1 "
                    "after Right changed LEVEL to HARD.",
    })
    for item in options:
        if "entries" in item:
            for entry in item["entries"]:
                strings.append({
                    "address": entry["address"],
                    "source": "options_menu:%d:%d"
                              % (item["index"], entry["index"]),
                    "text": entry["text"],
                    "terminator": entry["terminator"],
                    "font": 0x001FE000,
                    "scale": 1,
                    "tile_base": 0x03F0,
                    "char_map": char_map,
                    "evidence": "options group at 0x%06X"
                                % item["resource"],
                })
        else:
            strings.append({
                "address": item["address"],
                "source": "options_menu:%d" % item["index"],
                "text": item["text"],
                "terminator": item["terminator"],
                "font": 0x001FE000,
                "scale": 1,
                "tile_base": 0x03F0,
                "char_map": char_map,
                "evidence": "options page table 0x582FC",
            })

    passwords, count = page_strings(rom, PASSWORD_TABLE, kind="password")
    tables.append({
        "name": "passwords",
        "kind": "page_table",
        "table": PASSWORD_TABLE,
        "count": count,
        "consumer": 0x0058AF8,
        "font": 0x001FE8AC,
        "scale": 4,
        "tile_base": 0x041B,
        "evidence": "word 8 then nine long pointers at 0x58C62; 0x58AF8 "
                    "loads the table and compares the typed letters with each "
                    "name until the first high-bit byte.  The screen's "
                    "descriptor 0x58586 has tile base 0x641B (tile 0x41B, "
                    "flags 5); 1FE8AC is at tile 0x41B in the frame-1150 "
                    "state.",
    })
    for item in passwords:
        strings.append({
            "address": item["address"],
            "source": "passwords:%d" % item["index"],
            "text": item["text"],
            "terminator": item["terminator"],
            "font": 0x001FE8AC,
            "scale": 4,
            "tile_base": 0x041B,
            "char_map": char_map,
            "payload": item["payload"],
            "message": item["message"],
            "message_address": item["message_address"],
            "message_terminator": item["message_terminator"],
            "evidence": "password name and payload word after the terminator",
        })
        strings.append({
            "address": item["message_address"],
            "source": "passwords:%d:message" % item["index"],
            "text": item["message"],
            "terminator": item["message_terminator"],
            "font": 0x001FE8AC,
            "scale": 4,
            "tile_base": 0x041B,
            "char_map": char_map,
            "evidence": "message that follows the password payload word",
        })

    for descriptor in INLINE_DESCRIPTORS:
        fields, data, terminator = descriptor_string(rom, descriptor)
        font, scale, evidence = descriptor_font(fields)
        strings.append({
            "address": descriptor + 20,
            "source": "descriptor:%06X" % descriptor,
            "text": data,
            "terminator": terminator,
            "font": font,
            "scale": scale,
            "tile_base": fields[1] & 0x7FF,
            "char_map": char_map,
            "descriptor": descriptor,
            "descriptor_fields": fields,
            "evidence": "20-byte descriptor at 0x%06X, inline string at "
                        "descriptor+0x14; %s" % (descriptor, evidence),
        })

    for spec in PLAIN_STRINGS:
        data, terminator = read_string(rom, spec["address"])
        strings.append({
            "address": spec["address"],
            "source": "%s:%06X" % (spec["name"], spec["address"]),
            "text": data,
            "terminator": terminator,
            "font": spec["font"],
            "scale": spec["scale"],
            "tile_base": spec["tile_base"],
            "char_map": char_map,
            "routine": spec["routine"],
            "evidence": spec["evidence"],
        })

    return strings, tables


def glyph_tiles(font_tiles, char_map, tile_base, scale, data):
    """Return the tile indices a 0058EE-style renderer would use."""
    out = []
    for byte in data:
        if byte >= 0x80 or byte == 0x20:
            continue
        index = (byte - 0x20) & 0x3F
        glyph = char_map[index]
        if scale == 4:
            glyph *= 4
        elif scale == 2:
            glyph *= 2
        out.append((byte, tile_base + glyph))
    return out


def text_object_list(rom, address, tile_base, flags):
    """Reproduce the display list that 0058EE builds for one string.

    Returns a list of (character byte, entry word, glyph word, x) for the
    drawn characters plus the final entry count.  The list header is ``0002``
    followed by the count minus one and a zero byte; each entry is two words
    and two bytes.  The entry word starts at the descriptor's flag word and
    grows by 0x900 (or 0x1200) at every line break.
    """
    char_map = load_char_map(rom)
    widths = load_widths(rom)
    count = 0
    position = address
    while position < len(rom) and rom[position] < 0x80:
        count += 1
        position += 1
    if position >= len(rom):
        raise TextError("string %06X has no high-bit terminator" % address)
    start = -(count * (8 if flags & 4 else 4))
    x = start
    width = 8
    entries = []
    current = flags
    position = address
    while position < len(rom):
        byte = rom[position]
        position += 1
        if byte == 0xFF:
            break
        if byte >= 0x80:
            current += (0x1200 if flags & 1 else 0x900)
            x = start
            continue
        index = (byte - 0x20) & 0x3F
        if byte == 0x20 or index == 5:
            if index == 5:
                width = widths[index]
            if flags & 4:
                width *= 2
            x += width
            continue
        width = widths[index] if flags & 4 else 8
        glyph = char_map[index]
        if flags & 4:
            glyph *= 4
            width *= 2
        elif flags:
            glyph *= 2
        entries.append((byte, current, glyph, x & 0xFF))
        x += width
    return entries, count


def check_glyphs(rom, strings, fonts):
    limits = {font["address"]: font["tiles"] + font.get("tail_tiles", 0)
              for font in fonts}
    checked = 0
    for item in strings:
        if item.get("routine") == TILEMAP_TEXT_ROUTINE:
            mapping = load_render_map(rom)
            tiles_used = []
            for byte in item["text"]:
                if byte >= 0x80 or byte == 0x20:
                    continue
                index = (byte - 0x20) & 0x3F
                tiles_used.append((byte, item["tile_base"] + mapping[index]))
        else:
            tiles_used = glyph_tiles(
                limits.get(item["font"], 0), item["char_map"],
                item["tile_base"], item["scale"], item["text"])
        limit = limits.get(item["font"])
        if limit is None:
            raise TextError("%06X: unknown font %06X"
                            % (item["address"], item["font"]))
        for byte, tile in tiles_used:
            if tile >= item["tile_base"] + limit:
                raise TextError(
                    "%06X %s: character %02X maps to tile %03X, outside the "
                    "%d-tile font at tile %03X"
                    % (item["address"], item["source"], byte, tile, limit,
                       item["tile_base"]))
            checked += 1
    return checked


def write_strings(path, strings):
    lines = []
    for item in strings:
        lines.append("%06X %-24s %s"
                      % (item["address"], item["source"], escape(item["text"])))
    payload = ("\n".join(lines) + "\n").encode("utf-8")
    with open(path, "wb") as handle:
        handle.write(payload)
    return hashlib.sha256(payload).hexdigest(), len(lines)


def build(rom, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    fonts = build_fonts(rom, out_dir)
    strings, tables = collect(rom)
    glyphs = check_glyphs(rom, strings, FONTS)
    digest, count = write_strings(os.path.join(out_dir, "strings.txt"), strings)

    character_map = load_char_map(rom)
    widths = load_widths(rom)
    render_map = load_render_map(rom)
    manifest = {
        "strings_sha256": digest,
        "counts": {
            "fonts": len(fonts),
            "tables": len(tables),
            "descriptors": len(INLINE_DESCRIPTORS),
            "strings": count,
            "glyph_tiles_checked": glyphs,
        },
        "fonts": fonts,
        "routines": [
            {
                "address": "0x%06x" % routine["address"],
                "name": routine["name"],
                "arguments": routine["arguments"],
                "role": routine["role"],
            }
            for routine in ROUTINES
        ],
        "line_step": "0x%06x" % TEXT_LINE_STEP,
        "decimal_places": "0x%06x" % DECIMAL_PLACES,
        "character_map": {
            "address": "0x%06x" % CHAR_MAP,
            "entries": [
                {"character": "0x%02x" % (0x20 + index),
                 "glyph": character_map[index]}
                for index in range(64)
            ],
            "evidence": "0058EE loads it into a4 at 0x592A and indexes with "
                        "char-0x20 masked to six bits; 005A30 does the same.",
        },
        "character_width": {
            "address": "0x%06x" % CHAR_WIDTH,
            "entries": list(widths),
            "evidence": "0058EE loads it into a5 at 0x592E; the byte is the "
                        "x advance in pixels.",
        },
        "render_glyph_map": {
            "address": "0x%06x" % RENDER_GLYPH_MAP,
            "entries": [
                {"character": "0x%02x" % (0x20 + index),
                 "glyph": render_map[index]}
                for index in range(64)
            ],
            "evidence": "005D3A indexes it with char-0x20 and adds d1.",
        },
        "tables": [
            {
                "name": table["name"],
                "kind": table["kind"],
                "table": "0x%06x" % table["table"],
                "count": table["count"],
                "consumer": "0x%06x" % table["consumer"],
                "font": "0x%06x" % table["font"],
                "scale": table["scale"],
                "tile_base": "0x%03x" % table["tile_base"],
                "evidence": table["evidence"],
            }
            for table in tables
        ],
        "strings": [
            {
                "address": "0x%06x" % item["address"],
                "source": item["source"],
                "text": escape(item["text"]),
                "terminator": "0x%06x" % item["terminator"],
                "evidence": item["evidence"],
            }
            for item in strings
        ],
    }
    with open(os.path.join(out_dir, "manifest.json"), "w",
              encoding="utf-8") as handle:
        json.dump(manifest, handle, indent=2)
        handle.write("\n")
    return manifest


def main(argv):
    parser = argparse.ArgumentParser(
        description="decode Ristar fonts and text strings")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
    except OSError as error:
        print("text: error: %s" % error, file=sys.stderr)
        return 1

    try:
        manifest = build(rom, args.out)
    except (TextError, OSError, decompress.AssetError,
            png.PngError) as error:
        print("text: error: %s" % error, file=sys.stderr)
        return 1

    for font in manifest["fonts"]:
        print("%s %-14s tiles=%-4d %s"
              % (font["address"], font["name"], font["tiles"],
                 font["sheet"]))
    print("text: fonts=%d tables=%d descriptors=%d strings=%d glyphs=%d "
          "sha256=%s"
          % (manifest["counts"]["fonts"], manifest["counts"]["tables"],
             manifest["counts"]["descriptors"],
             manifest["counts"]["strings"],
             manifest["counts"]["glyph_tiles_checked"],
             manifest["strings_sha256"]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
