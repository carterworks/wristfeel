#!/usr/bin/env python3
"""Describe every Ristar stage and the data its loader reads.

The stage index is the byte at work RAM FFE57D.  Values 0..20 are the twenty
one round/act stages (ROUND 1-1 .. LAST BOSS, names from the text table at
0005C17E); values 21..36 are sixteen bonus stages entered through 0013582.
The object table has three more entries (37..39) that no scene references.
The same index selects the per-stage records in the tables below, except
where a table stops before 40 entries.

Writes build/assets/levels/level_NN.json for every stage and a manifest.json
that records the tables, the format of each record and the proof status.
Nothing under build/ is committed.
"""

import argparse
import hashlib
import json
import os
import re
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import decompress
import maps

OBJECT_TABLE = 0x00052A
OBJECT_TABLE_COUNT = 40
REACHABLE_STAGE_COUNT = 37
OBJECT_HEADER = 2
OBJECT_RECORD = 0x1A

BLOCK_MAP_TABLE = 0x188796
BLOCK_MAP_COUNT = 85
BLOCK_DEFINITION_TABLE = 0x163726
BLOCK_DEFINITION_COUNT = 48

TILE_ATTRIBUTE_BYTES = 0x188ED8
TILE_ATTRIBUTE_BYTES_COUNT = 42
TILE_ATTRIBUTE_WORDS = 0x18940A
TILE_ATTRIBUTE_WORDS_COUNT = 48

MAIN_TILE_GRAPHICS = 0x1290B2
MAIN_TILE_GRAPHICS_COUNT = 21
MAIN_SECONDARY_GRAPHICS = 0x129162
MAIN_BACKGROUND_GRAPHICS = 0x12910A
MAIN_BACKGROUND_COUNT = 21
MAIN_VRAM_OFFSETS = 0x1402C
MAIN_FOREGROUND_CHUNKS = 0x11C5AC
MAIN_BACKGROUND_CHUNKS = 0x11C65C
MAIN_CHUNK_COUNT = 44
MAIN_CHUNK_RECORD = 8

BONUS_TILE_GRAPHICS = 0x1856B4

PALETTE_TABLE = 0x11C000
PALETTE_RECORD = 0x40
MAIN_PALETTE_COUNT = 21
OBJECT_PALETTE_TABLE = 0x3084
OBJECT_PALETTE_RECORD = 0x20

SCROLL_LIMITS = 0x89B2
SCROLL_LIMIT_COUNT = 21
SOUND_TABLE = 0x8F1C
CALLBACK_GROUP_TABLE = 0x8F50
CALLBACK_TABLE = 0x8F78
CALLBACK_RECORD = 8
LEVEL_SETUP_TABLE = 0x902A

LEVEL_NAME_TABLE = 0x5C17E
LEVEL_NAME_RECORD = 14
LEVEL_NAME_COUNT = 21
PLANET_NAME_ADDRESS = 0x5BB42

RAM_CODE_SOURCE = 0x8A96
RAM_CODE_SIZE = 2218
START_TABLE_OFFSET = 0x3C6
START_TABLE_RECORD = 8

STAGE_KIND_MAIN = "round"
STAGE_KIND_BONUS = "bonus"


def read_long(rom, address):
    return struct.unpack_from(">I", rom, address)[0]


def read_word(rom, address):
    return struct.unpack_from(">H", rom, address)[0]


def read_signed_word(rom, address):
    return struct.unpack_from(">h", rom, address)[0]


def hex_address(value):
    return "%06X" % value


def clean_text(raw):
    return "".join(" " if byte in (0x25, 0xFE) else chr(byte)
                   for byte in raw if 0x20 <= byte < 0x7F or byte in (0x25, 0xFE))


def level_names(rom):
    names = []
    for index in range(LEVEL_NAME_COUNT):
        start = LEVEL_NAME_TABLE + index * LEVEL_NAME_RECORD
        raw = rom[start:start + LEVEL_NAME_RECORD]
        text = clean_text(raw.split(b"\xff")[0]).strip()
        names.append(text)
    return names


def planet_names(rom):
    text = rom[PLANET_NAME_ADDRESS:PLANET_NAME_ADDRESS + 0x100]
    names = []
    current = bytearray()
    for byte in text:
        if byte == 0xFF:
            value = clean_text(bytes(current)).strip()
            if value.startswith("PLANET") or value.startswith("CASTLE"):
                names.append(value)
            current = bytearray()
        elif byte == 0x00 and current:
            value = clean_text(bytes(current)).strip()
            if value.startswith("PLANET") or value.startswith("CASTLE"):
                names.append(value)
            current = bytearray()
        else:
            current.append(byte)
    return names


def stage_identity(level, names, planets):
    if level >= REACHABLE_STAGE_COUNT:
        name = "UNREFERENCED OBJECT LIST %d" % (level - REACHABLE_STAGE_COUNT + 1)
    elif level < len(names):
        name = names[level]
    else:
        name = "BONUS STAGE %d" % (level - 20)
    match = re.match(r"ROUND (\d)-(\d)$", name)
    if match:
        round_number = int(match.group(1))
        act = int(match.group(2))
        planet = planets[round_number - 1] if round_number - 1 < len(planets) else ""
        return {
            "name": name,
            "round": round_number,
            "act": act,
            "planet": planet,
            "kind": STAGE_KIND_MAIN,
        }
    match = re.match(r"ROUND (\d) BOSS$", name)
    if match:
        round_number = int(match.group(1))
        planet = planets[round_number - 1] if round_number - 1 < len(planets) else ""
        return {
            "name": name,
            "round": round_number,
            "act": "boss",
            "planet": planet,
            "kind": STAGE_KIND_MAIN,
        }
    if name == "LAST BOSS":
        planet = planets[6] if len(planets) > 6 else ""
        return {
            "name": name,
            "round": 7,
            "act": "last-boss",
            "planet": planet,
            "kind": STAGE_KIND_MAIN,
        }
    return {
        "name": name,
        "round": None,
        "act": None,
        "planet": "",
        "kind": STAGE_KIND_BONUS,
    }


def object_record(rom, address):
    raw = rom[address:address + OBJECT_RECORD]
    words = [read_word(rom, address + 2 * index) for index in range(11)]
    return {
        "routine": "%04X" % words[0],
        "flags": "%04X" % words[1],
        "x": words[2],
        "y": words[3],
        "params": [words[4], words[5], words[6], words[7]],
        "subtype": "%04X" % words[8],
        "cull_x": words[9],
        "cull_y": words[10],
        "state": "%04X" % read_word(rom, address + 0x16),
        "count": rom[address + 0x18] + 1,
        "list": rom[address + 0x19] & 0x0F,
        "flag": (rom[address + 0x19] >> 7) & 1,
        "raw": raw.hex(),
    }


def object_list(rom, level):
    offset = read_signed_word(rom, OBJECT_TABLE + 2 * level)
    entry = (OBJECT_TABLE + offset) & 0xFFFFFF
    header = rom[entry:entry + OBJECT_HEADER]
    source = (entry + OBJECT_HEADER) & 0xFFFFFF
    result = decompress.decode(rom, "enigma", source)
    data = result["data"]
    records = []
    position = 2
    while position + OBJECT_RECORD <= len(data):
        if read_word(data, position) == 0:
            break
        records.append(object_record(data, position))
        position += OBJECT_RECORD
    palette_index = header[0]
    return {
        "table": hex_address(OBJECT_TABLE),
        "entry": level,
        "entry_address": hex_address(entry),
        "header": header.hex(),
        "leading_word": "%04X" % read_word(data, 0),
        "palette_index": palette_index,
        "palette_address": hex_address(OBJECT_PALETTE_TABLE +
                                        OBJECT_PALETTE_RECORD * palette_index),
        "source": hex_address(source),
        "compressed": result["compressed"],
        "size": len(data),
        "sha1": hashlib.sha1(data).hexdigest(),
        "records": records,
        "record_count": len(records),
        "state_words": ["%04X" % read_word(data, 2 + OBJECT_RECORD * index + 0x16)
                        for index in range(len(records))],
    }


def word_offset_table(rom, base, index, extra=0):
    relative = read_signed_word(rom, base + 2 * index)
    return (base + relative + extra) & 0xFFFFFF


def long_table(rom, base, index):
    return read_long(rom, base + 4 * index)


def chunk_record(rom, base, index, extra=0):
    address = base + MAIN_CHUNK_RECORD * index
    source = read_long(rom, address)
    count = read_word(rom, address + 4)
    data = bytearray(decompress.decode(rom, "enigma", source)["data"])
    for entry in range(count + 1):
        if 2 * entry + 2 <= len(data):
            value = read_word(data, 2 * entry)
            struct.pack_into(">H", data, 2 * entry, (value + extra) & 0xFFFF)
    return {
        "table": hex_address(base),
        "entry": index,
        "source": hex_address(source),
        "words": count + 1,
        "size": len(data),
        "tile_offset": extra,
        "grid": _word_grid(bytes(data), 32),
        "data_sha1": hashlib.sha1(bytes(data)).hexdigest(),
    }


def _word_grid(data, width):
    if width <= 0:
        return []
    return [
        ["%04X" % read_word(data, offset + 2 * column)
         for column in range(min(width, max(0, (len(data) - offset) // 2)))]
        for offset in range(0, len(data), 2 * width)
    ]


def tile_graphics(rom, address, decode_format):
    if decode_format == "enigma":
        result = decompress.decode(rom, "enigma", address)
        return {
            "format": "enigma",
            "source": hex_address(address),
            "compressed": result["compressed"],
            "size": len(result["data"]),
            "sha1": hashlib.sha1(result["data"]).hexdigest(),
        }
    result = maps.decode_tile_graphics(rom, address)
    return {
        "format": "004916-4bpp",
        "source": hex_address(address),
        "header": result["header"],
        "xor": result["xor"],
        "longwords": result["longwords"],
        "size": result["bytes"],
        "tiles": len(result["tiles"]),
        "sha1": hashlib.sha1(bytes.fromhex("".join(result["words"]))).hexdigest(),
    }


def attribute_blob(rom, base, index):
    address = word_offset_table(rom, base, index)
    result = decompress.decode(rom, "enigma", address)
    return {
        "table": hex_address(base),
        "entry": index,
        "source": hex_address(address),
        "size": len(result["data"]),
        "sha1": hashlib.sha1(result["data"]).hexdigest(),
    }


def palette(rom, level):
    if level >= MAIN_PALETTE_COUNT:
        return None
    offset = read_word(rom, PALETTE_TABLE + 2 * level)
    address = PALETTE_TABLE + offset
    data = rom[address:address + PALETTE_RECORD]
    return {
        "table": hex_address(PALETTE_TABLE),
        "address": hex_address(address),
        "words": ["%04X" % read_word(data, 2 * index)
                  for index in range(PALETTE_RECORD // 2)],
    }


def object_palette(rom, list_document):
    address = (OBJECT_PALETTE_TABLE +
               OBJECT_PALETTE_RECORD * list_document["palette_index"])
    data = rom[address:address + OBJECT_PALETTE_RECORD]
    return {
        "address": hex_address(address),
        "index": list_document["palette_index"],
        "words": ["%04X" % read_word(data, 2 * index)
                  for index in range(OBJECT_PALETTE_RECORD // 2)],
    }


def start_and_bounds(rom, level):
    if level >= MAIN_PALETTE_COUNT:
        return None
    blob = decompress.decode(rom, "enigma", RAM_CODE_SOURCE)["data"]
    if len(blob) < RAM_CODE_SIZE:
        return None
    offset = START_TABLE_OFFSET + START_TABLE_RECORD * level
    words = [read_word(blob, offset + 2 * index) for index in range(4)]
    return {
        "source": hex_address(RAM_CODE_SOURCE),
        "offset": "%03X" % offset,
        "start_x": words[0],
        "start_y": words[2],
        "start_pixels": [words[0] * 16, words[2] * 16],
        "right_bound": words[1],
        "bottom_bound": words[3],
        "camera_x_max": (words[1] + 0x30) & 0xFFFF,
    }


def scroll_limits(rom, level):
    if level >= SCROLL_LIMIT_COUNT:
        return None
    width = read_word(rom, SCROLL_LIMITS + 4 * level)
    height = read_word(rom, SCROLL_LIMITS + 4 * level + 2)
    return {
        "table": hex_address(SCROLL_LIMITS),
        "width": width,
        "height": height,
    }


def callbacks(rom, level):
    if level >= MAIN_PALETTE_COUNT:
        return None
    group = rom[CALLBACK_GROUP_TABLE + level]
    record = CALLBACK_TABLE + CALLBACK_RECORD * group
    if record + CALLBACK_RECORD > len(rom):
        return {"group": group, "record": None}
    return {
        "group": group,
        "record": hex_address(record),
        "vint_callback": hex_address(read_long(rom, record)),
        "second_callback": hex_address(read_long(rom, record + 4)),
    }


def setup_target(rom, level):
    if level >= 21:
        return None
    return {
        "table": hex_address(LEVEL_SETUP_TABLE),
        "offset": "%04X" % read_word(rom, LEVEL_SETUP_TABLE + 2 * level),
        "target": hex_address(LEVEL_SETUP_TABLE +
                              read_word(rom, LEVEL_SETUP_TABLE + 2 * level)),
    }


def main_level(rom, level, names, planets):
    identity = stage_identity(level, names, planets)
    document = {
        "stage": level,
        "identity": identity,
        "stage_index_ram": "FFE57D",
        "tileset_id_ram": "FFE500",
        "variant_ram": "FFE501",
    }
    document["objects"] = object_list(rom, level)
    document["object_palette"] = object_palette(rom, document["objects"])
    document["palette"] = palette(rom, level)
    document["start"] = start_and_bounds(rom, level)
    document["scroll_limits"] = scroll_limits(rom, level)
    document["music"] = {
        "table": hex_address(SOUND_TABLE),
        "value": rom[SOUND_TABLE + level] if level < 0x15 else None,
    }
    document["callbacks"] = callbacks(rom, level)
    document["setup"] = setup_target(rom, level)

    block_map_source = long_table(rom, BLOCK_MAP_TABLE, level)
    block_definition_source = long_table(rom, BLOCK_DEFINITION_TABLE, level)
    layout = maps.decode_block_layout(rom, block_map_source,
                                      block_definition_source)
    document["layout"] = {
        "block_map_table": hex_address(BLOCK_MAP_TABLE),
        "block_map_source": hex_address(block_map_source),
        "block_definition_table": hex_address(BLOCK_DEFINITION_TABLE),
        "block_definition_source": hex_address(block_definition_source),
        "block_definitions_bytes": layout["block_definitions_bytes"],
        "blocks": layout["blocks"],
        "block_grid": layout["block_grid"],
        "rectangle_pixels": [
            len(layout["block_grid"][0]) * 256,
            len(layout["block_grid"]) * 256,
        ],
    }
    document["tile_attributes"] = {
        "bytes": attribute_blob(rom, TILE_ATTRIBUTE_BYTES, level),
        "words": attribute_blob(rom, TILE_ATTRIBUTE_WORDS, level),
    }

    if level < 2:
        tile_format = "enigma"
    else:
        tile_format = "004916-4bpp"
    document["graphics"] = {
        "tiles": tile_graphics(rom, long_table(rom, MAIN_TILE_GRAPHICS, level),
                               tile_format),
        "tiles_vram": 0x3860 if level < 2 else 0x2400,
        "tiles_role": ("title-card art per tools/assets/tiles.py; the same "
                       "014058 loader runs at stage start"),
        "background": tile_graphics(
            rom, long_table(rom, MAIN_BACKGROUND_GRAPHICS, level), "004916-4bpp"),
        "background_vram": ((0x120 + read_word(rom, MAIN_VRAM_OFFSETS + 2 * level)) * 32) & 0xFFFF,
    }
    if level < 2:
        document["graphics"]["secondary"] = tile_graphics(
            rom, MAIN_SECONDARY_GRAPHICS, "enigma")
    document["graphics"]["foreground_chunk"] = chunk_record(
        rom, MAIN_FOREGROUND_CHUNKS, level, 0x120)
    document["graphics"]["background_chunk"] = chunk_record(
        rom, MAIN_BACKGROUND_CHUNKS, level,
        0x120 + read_word(rom, MAIN_VRAM_OFFSETS + 2 * level))
    return document


def bonus_level(rom, level, names, planets):
    identity = stage_identity(level, names, planets)
    document = {
        "stage": level,
        "identity": identity,
        "referenced": level < REACHABLE_STAGE_COUNT,
        "stage_index_ram": "FFE57D",
        "tileset_id_ram": "FFE500",
        "variant_ram": "FFE501",
    }
    document["objects"] = object_list(rom, level)
    document["object_palette"] = object_palette(rom, document["objects"])
    document["palette"] = None
    document["start"] = None
    document["scroll_limits"] = None
    document["music"] = {
        "table": hex_address(SOUND_TABLE),
        "value": None,
    }
    document["callbacks"] = callbacks(rom, level) if level < 0x15 else None
    document["setup"] = None

    block_map_source = long_table(rom, BLOCK_MAP_TABLE, level)
    block_definition_source = long_table(rom, BLOCK_DEFINITION_TABLE, level)
    layout = maps.decode_block_layout(rom, block_map_source,
                                      block_definition_source)
    document["layout"] = {
        "block_map_table": hex_address(BLOCK_MAP_TABLE),
        "block_map_source": hex_address(block_map_source),
        "block_definition_table": hex_address(BLOCK_DEFINITION_TABLE),
        "block_definition_source": hex_address(block_definition_source),
        "block_definitions_bytes": layout["block_definitions_bytes"],
        "blocks": layout["blocks"],
        "block_grid": layout["block_grid"],
        "rectangle_pixels": [
            len(layout["block_grid"][0]) * 256,
            len(layout["block_grid"]) * 256,
        ],
    }
    document["tile_attributes"] = {
        "bytes": attribute_blob(rom, TILE_ATTRIBUTE_BYTES, level),
        "words": attribute_blob(rom, TILE_ATTRIBUTE_WORDS, level),
    }
    bonus_graphics = long_table(rom, BONUS_TILE_GRAPHICS, level)
    document["graphics"] = {
        "tiles": (tile_graphics(rom, bonus_graphics, "enigma")
                  if 0x1000 <= bonus_graphics < len(rom) else None),
        "tiles_table": hex_address(BONUS_TILE_GRAPHICS),
        "tiles_vram": None,
        "background": None,
        "background_vram": None,
        "foreground_chunk": None,
        "background_chunk": None,
        "note": ("bonus stages use 163726 for the block definitions and "
                 "1856B4 for tile graphics; 64000/64050 belong to the "
                 "10-level 54EB2 mini-game, not to this stage"
                 if level < REACHABLE_STAGE_COUNT else
                 "stage 37..39 are past the 37-entry bonus graphics table"),
    }
    return document


def layout_sources(rom, level):
    return (long_table(rom, BLOCK_MAP_TABLE, level),
            long_table(rom, BLOCK_DEFINITION_TABLE, level))


def manifest(rom):
    return {
        "stage_index_ram": {
            "address": "FFE57D",
            "evidence": "004284/007B44 read it, 005BC46 level select writes it",
            "count": OBJECT_TABLE_COUNT,
            "main": {"range": [0, 20], "names": "0005C17E, 21 records of 14 bytes"},
            "bonus": {"range": [21, 36], "evidence": "013582 sets E57D = E62A + 15"},
            "unreferenced": {"range": [37, 39], "evidence": "past the 37-entry table 001856B4"},
        },
        "tileset": {
            "address": "FFE500",
            "evidence": "007938/007B44: E500 = word(008124 + 2*E57D); byte select",
            "variant": "FFE501",
        },
        "tables": [
            {
                "rom": hex_address(OBJECT_TABLE),
                "name": "object placement list",
                "records": OBJECT_TABLE_COUNT,
                "entry": "signed 16-bit offset from 0052A; blob starts at 0052A+offset+2",
                "format": "two header bytes then Enigma LZSS",
                "consumer": "042BAE -> 004BBE -> 0425FE; spawn 00551E",
                "proof": "proven: 0425FE and 042BAE are called in the check",
            },
            {
                "rom": hex_address(BLOCK_DEFINITION_TABLE),
                "name": "block definitions",
                "records": BLOCK_DEFINITION_COUNT,
                "entry": "32-bit pointer",
                "format": "Enigma; 200-byte blocks of 16x16 16-bit tile words",
                "consumer": "008854 -> 004BBE to FF0000; 01429C indexes it",
                "proof": "proven: FF0000 at frame 1750 equals the decode",
            },
            {
                "rom": hex_address(BLOCK_MAP_TABLE),
                "name": "block index map",
                "records": BLOCK_MAP_COUNT,
                "entry": "32-bit pointer",
                "format": "row-run: (count-1, rows-1, count bytes); 64x8 bytes",
                "consumer": "008854 -> 01430A to FFFFA400; 01429C reads it",
                "proof": "proven: 01430A and FFFFA400 at frame 1750",
            },
            {
                "rom": hex_address(TILE_ATTRIBUTE_BYTES),
                "name": "tile collision bytes",
                "records": TILE_ATTRIBUTE_BYTES_COUNT,
                "entry": "signed 16-bit offset from 188ED8",
                "format": "Enigma; one byte per tile index (0..0x1FF)",
                "consumer": "013F60 -> 004BBE to FFFFB000; 01FC94 reads it",
                "proof": "proven: FFFFB000 at frame 1800",
            },
            {
                "rom": hex_address(TILE_ATTRIBUTE_WORDS),
                "name": "tile attribute words",
                "records": TILE_ATTRIBUTE_WORDS_COUNT,
                "entry": "signed 16-bit offset from 18940A",
                "format": "Enigma; one 16-bit word per tile index",
                "consumer": "013F80 -> 004BBE to FFFFB200; 01FC94 reads it",
                "proof": "proven: FFFFB200 at frame 1800",
            },
            {
                "rom": hex_address(MAIN_TILE_GRAPHICS),
                "name": "main stage tile graphics",
                "records": MAIN_TILE_GRAPHICS_COUNT,
                "entry": "32-bit pointer",
                "format": "Enigma for 0..1, 004916 4bpp stream for 2..20",
                "consumer": "014058; VRAM 3860 for 0..1, 2400 for 2..20",
                "proof": "proven: 0x129EDE found at VRAM 3860; 004916 runner",
            },
            {
                "rom": "0008A418",
                "name": "streamed level tile banks",
                "records": 10,
                "entry": "4-byte records: signed 16-bit offset from 8A418, index byte at FFE80E",
                "format": "Enigma; deferred start 004C24 to FFFF7000",
                "consumer": "055E3E; tiles.py verifies entries 6..9 at VRAM F000",
                "proof": "code only for the index; tiles.py has a frame match",
            },
            {
                "rom": hex_address(MAIN_BACKGROUND_GRAPHICS),
                "name": "main stage background tile graphics",
                "records": MAIN_BACKGROUND_COUNT,
                "entry": "32-bit pointer",
                "format": "004916 4bpp stream",
                "consumer": "014216; VRAM ((120+01402C[level])*32)&FFFF",
                "proof": "proven: 0x12EC24 found at VRAM 6480",
            },
            {
                "rom": hex_address(MAIN_FOREGROUND_CHUNKS),
                "name": "foreground tilemap chunk",
                "records": MAIN_CHUNK_COUNT,
                "entry": "8-byte record: 32-bit pointer, word count, padding",
                "format": "Enigma tilemap, 32 words wide, tile base +120",
                "consumer": "013FBA -> 0144F0 to FFFF8000",
                "proof": "proven: FFFF8000 at frame 1750",
            },
            {
                "rom": hex_address(MAIN_BACKGROUND_CHUNKS),
                "name": "background tilemap chunk",
                "records": MAIN_CHUNK_COUNT,
                "entry": "8-byte record: 32-bit pointer, word count, padding",
                "format": "Enigma tilemap, 32 words wide, tile base +120+01402C[level]",
                "consumer": "013FEA -> 0144F0 to FFFFB600",
                "proof": "proven: FFFFB600 at frame 1750",
            },
            {
                "rom": hex_address(PALETTE_TABLE),
                "name": "main stage palette",
                "records": MAIN_PALETTE_COUNT,
                "entry": "word offset from 11C000; 64 bytes (32 colours)",
                "format": "big-endian CRAM words",
                "consumer": "014260 -> FFFEF00; 00E142 uploads",
                "proof": "proven: FFEF00 and CRAM at frame 1800",
            },
            {
                "rom": hex_address(OBJECT_PALETTE_TABLE),
                "name": "object palette group",
                "records": 24,
                "entry": "32-byte record selected by object-list header byte 0",
                "format": "16 big-endian CRAM words",
                "consumer": "042BAE -> 005F64 to FFEF60",
                "proof": "proven: 0042BAE runner and state palette",
            },
            {
                "rom": "001FB7A",
                "name": "tile type table",
                "records": 256,
                "entry": "one byte per tile attribute index",
                "format": "raw bytes",
                "consumer": "01FC94/01FF1C read it after 01429C and FFFFB000",
                "proof": "code only",
            },
            {
                "rom": "001F3FA",
                "name": "tile height/slope table",
                "records": "256*16",
                "entry": "byte at (type << 4) | orientation nibble",
                "format": "signed byte heights",
                "consumer": "01FC94/01FF1C",
                "proof": "code only",
            },
            {
                "rom": "001429C",
                "name": "block tile lookup",
                "records": None,
                "entry": "x/y pixel position",
                "format": "reads FFFFA400 block index and FF0000 block words",
                "consumer": "01FC94, 01FD90, 01FF1C, 02007E",
                "proof": "proven by code; block map and block words verified",
            },
            {
                "rom": hex_address(SCROLL_LIMITS),
                "name": "level pixel size",
                "records": SCROLL_LIMIT_COUNT,
                "entry": "two words per stage",
                "format": "width, height in pixels",
                "consumer": "00890C -> FFF000 (+0 word, +8 word)",
                "proof": "proven: FFF000 at frame 1800",
            },
            {
                "rom": hex_address(SOUND_TABLE),
                "name": "stage sound command",
                "records": 21,
                "entry": "one byte per stage",
                "format": "byte passed to 006474 (sound queue)",
                "consumer": "008ECE",
                "proof": "code only",
            },
            {
                "rom": hex_address(CALLBACK_TABLE),
                "name": "stage vblank callbacks",
                "records": 14,
                "entry": "byte group from 008F50, then 8-byte record",
                "format": "two 32-bit callbacks",
                "consumer": "008F32",
                "proof": "code only",
            },
            {
                "rom": hex_address(LEVEL_SETUP_TABLE),
                "name": "stage setup jump table",
                "records": 21,
                "entry": "word offset from 00902A",
                "format": "code target",
                "consumer": "008FE8",
                "proof": "code only",
            },
            {
                "rom": hex_address(RAM_CODE_SOURCE),
                "name": "stage start and bounds",
                "records": 21,
                "entry": "inside the FF9000 RAM code at blob offset 3C6, 8 bytes",
                "format": "start x (16px), right bound (px), start y (16px), bottom bound (px)",
                "consumer": "FF92B4 code writes FFE504/FFE5AE/FFE506/FFE508",
                "proof": "proven: E504/E5AE/E506/E508 at frame 1800",
            },
        ],
    }


def describe(rom, level, names, planets):
    if level < 21:
        return main_level(rom, level, names, planets)
    return bonus_level(rom, level, names, planets)


def write_json(path, document):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        json.dump(document, handle, indent=1, sort_keys=True)
        handle.write("\n")


def main(argv):
    parser = argparse.ArgumentParser(
        description="describe Ristar stages and their loaded data")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--stage", type=int, default=None)
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
    except OSError as error:
        print("levels: error: %s" % error, file=sys.stderr)
        return 1

    names = level_names(rom)
    planets = planet_names(rom)
    stages = range(OBJECT_TABLE_COUNT) if args.stage is None else [args.stage]

    try:
        for level in stages:
            if level < 0 or level >= OBJECT_TABLE_COUNT:
                raise ValueError("stage %d is outside 0..%d"
                                 % (level, OBJECT_TABLE_COUNT - 1))
            document = describe(rom, level, names, planets)
            write_json(os.path.join(args.out,
                                    "level_%02d.json" % level), document)
        write_json(os.path.join(args.out, "manifest.json"), manifest(rom))
    except (decompress.AssetError, ValueError, struct.error) as error:
        print("levels: error: %s" % error, file=sys.stderr)
        return 1
    print("levels: wrote %d stage descriptions to %s" % (len(stages), args.out))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
