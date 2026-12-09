#!/usr/bin/env python3
"""Decode the object animation scripts and the sprite mapping tables.

Formats
-------

Animation table (routine 0x005176, one-shot variant 0x0051C2)
    A table of 16-bit signed offsets from its own base, indexed with the word
    at slot +0x06 (a byte offset, so animation k is entry k).  Each entry
    points at a record:

        byte  count      number of frames in this script
        byte  duration   ticks per frame
        byte  frame[count]  sprite mapping frame numbers

    0x005176 adds one to the timer at slot +0x0C; when timer + 1 reaches the
    duration it clears the timer and advances the frame index at +0x0D.  When
    the index reaches the count it wraps to zero and sets bit 2 of the flags
    at +0x02.  The record's frame id lands in slot +0x03.  A record whose
    count byte is zero is the "no animation" case: 0x005176 clears the frame
    index and copies the duration byte to the frame instead.

Sprite mapping table (routine 0x005050)
    A table of 16-bit signed offsets from its own base, indexed with the frame
    id at slot +0x03.  A frame record is:

        byte  count-1    a value with bit 7 set terminates with no sprites
        byte  index      copied to slot +0x04 (box/size index for 0x04245C)
        piece[count+1]   six bytes each:
            byte  dy        signed y offset from slot +0x2A
            byte  size      bits 1-0 height-1, bits 3-2 width-1
            word  attr      tile offset from slot +0x0E, bit 11 = h flip
            byte  flip        h-flip control; doubles as dx when +2 bit 7 is clear
            byte  dx2       x offset used when +2 bit 7 is set

    0x005050 writes four words per piece into the sprite attribute buffer at
    0xFFFFEC00: y, size|link, attribute and x.  Bit 7 of the slot flags at
    +0x02 toggles bit 11 of every attribute word (a byte bchg) and selects
    dx2; without it the register uses flip as the signed x offset.  Bit 6
    draws the object upward (negate dy, shift by ((flip&3)+1) tiles and set
    the v-flip bit), bit 4 suppresses the priority bit, bit 5 allows x == 0.

Tile sources
------------
A piece's tile is (attr + slot +0x0E) & 0x7FF and its palette is bits 14-13
of the same sum.  Only the VRAM regions with a verified static blob are
rendered with pixels; every other piece is drawn as a filled rectangle with
its tile index, because the tile data of those objects is not a static ROM
blob (see docs/notes/assets_objects.md).
"""

import argparse
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import decompress
import png
import tiles

TILE_BYTES = 32
TILE_WIDTH = 8
TILE_HEIGHT = 8

ANIMATION_TABLES = [
    (0x0105F4, 1, "size"),
    (0x01069C, 4, "size"),
    (0x0127CC, 1, "size"),
    (0x0132B4, 4, "size"),
    (0x01C4D0, 5, "size"),
    (0x01E7D0, 6, "size"),
    (0x01E808, 1, "size"),
    (0x01E914, 2, "code"),
    (0x01EB7A, 4, "size"),
    (0x021906, 3, "code"),
    (0x021EBE, 2, "code"),
    (0x0225D2, 9, "code"),
    (0x0229F2, 5, "size"),
    (0x022B8A, 2, "size"),
    (0x023938, 3, "code"),
    (0x023950, 5, "code"),
    (0x024E26, 1, "code"),
    (0x024E32, 4, "code"),
    (0x024E54, 5, "code"),
    (0x024E7C, 3, "code"),
    (0x024EB8, 3, "code"),
    (0x025824, 7, "code"),
    (0x025F66, 4, "code"),
    (0x02603C, 1, "size"),
    (0x02636E, 1, "size"),
    (0x0265B4, 2, "code"),
    (0x02679C, 1, "size"),
    (0x029252, 5, "size"),
    (0x02927C, 3, "code"),
    (0x02928E, 3, "code"),
    (0x0292AE, 2, "code"),
    (0x0292BA, 2, "code"),
    (0x0292CA, 1, "code"),
    (0x02AA12, 3, "code"),
    (0x02AA24, 1, "code"),
    (0x02AA2C, 4, "code"),
    (0x02C4B8, 1, "size"),
    (0x02D12E, 4, "code"),
    (0x02D150, 6, "code"),
    (0x02DAA2, 2, "code"),
    (0x02DAB2, 5, "code"),
    (0x02EA5A, 1, "size"),
    (0x02EE9E, 14, "code"),
    (0x02EFA8, 1, "size"),
    (0x02F230, 2, "size"),
    (0x02FD0A, 1, "code"),
    (0x02FEAA, 6, "code"),
    (0x0312E6, 4, "code"),
    (0x03131A, 2, "code"),
    (0x031346, 3, "size"),
    (0x031D28, 4, "size"),
    (0x031D52, 2, "code"),
    (0x032A62, 15, "code"),
    (0x032D90, 3, "code"),
    (0x0334E6, 2, "size"),
    (0x034790, 6, "code"),
    (0x0347D6, 2, "code"),
    (0x0356CE, 4, "code"),
    (0x0356F0, 4, "code"),
    (0x03571C, 1, "size"),
    (0x035724, 2, "code"),
    (0x036C7E, 3, "code"),
    (0x036E0C, 4, "size"),
    (0x037312, 3, "code"),
    (0x038456, 9, "size"),
    (0x0384D4, 1, "size"),
    (0x0384DA, 3, "code"),
    (0x039604, 3, "code"),
    (0x03961C, 4, "code"),
    (0x03A6EA, 1, "code"),
    (0x03B10E, 3, "code"),
    (0x03B976, 1, "code"),
    (0x03BDAA, 1, "size"),
    (0x03C570, 1, "code"),
    (0x03C81A, 1, "size"),
    (0x03C90C, 2, "size"),
    (0x03C9EE, 1, "size"),
    (0x03CD04, 5, "code"),
    (0x03DC9E, 3, "code"),
    (0x03DE6A, 3, "code"),
    (0x03DFA2, 2, "code"),
    (0x03E356, 1, "code"),
    (0x03E616, 2, "size"),
    (0x03EAE8, 2, "code"),
    (0x03EC3A, 1, "size"),
    (0x03ECFA, 1, "code"),
    (0x03F01C, 1, "size"),
    (0x03FD7E, 9, "code"),
    (0x0406CE, 2, "code"),
    (0x040AAA, 7, "size"),
    (0x04124E, 2, "code"),
    (0x041402, 1, "size"),
    (0x042C98, 2, "size"),
    (0x043C4E, 1, "code"),
    (0x043C7E, 1, "code"),
    (0x043C88, 2, "size"),
    (0x043C98, 2, "code"),
    (0x043CA4, 8, "size"),
    (0x0442DA, 4, "size"),
    (0x045A02, 4, "size"),
    (0x046342, 1, "size"),
    (0x04634A, 4, "size"),
    (0x046410, 4, "size"),
    (0x0474D4, 2, "code"),
    (0x0474E4, 1, "code"),
    (0x0474F6, 2, "code"),
    (0x047508, 1, "size"),
    (0x04750E, 2, "size"),
    (0x047746, 1, "size"),
    (0x048140, 1, "code"),
    (0x0483D6, 1, "size"),
    (0x0486AE, 2, "code"),
    (0x0487B8, 2, "code"),
    (0x048FA6, 1, "code"),
    (0x0491BC, 2, "code"),
    (0x04AB74, 8, "size"),
    (0x04ABD4, 3, "code"),
    (0x04ABEC, 2, "size"),
    (0x04B088, 2, "code"),
    (0x04BA2C, 4, "size"),
    (0x04BAA0, 2, "code"),
    (0x04BCAA, 1, "size"),
    (0x04BD5A, 1, "size"),
    (0x04CCD4, 4, "code"),
    (0x04CCF2, 5, "size"),
    (0x04CE70, 2, "size"),
    (0x04CF9E, 1, "size"),
    (0x04D008, 1, "size"),
    (0x04D936, 1, "code"),
    (0x04DCC4, 2, "size"),
    (0x04DEC2, 1, "size"),
    (0x04E310, 2, "code"),
    (0x04F8F4, 3, "code"),
    (0x0502A0, 1, "size"),
    (0x0518F4, 3, "code"),
    (0x05207A, 1, "size"),
    (0x052C40, 1, "size"),
    (0x053414, 19, "size"),
    (0x054432, 1, "code"),
    (0x0594AC, 3, "size"),
    (0x0594DA, 3, "code"),
    (0x059E4C, 2, "size"),
    (0x05A2AC, 2, "size"),
    (0x05AFF0, 2, "code"),
    (0x05B052, 1, "size"),
    (0x05B118, 1, "size"),
    (0x05B1E6, 1, "size"),
    (0x060112, 1, "code"),
    (0x06046E, 4, "code"),
    (0x060B90, 4, "size"),
]

MAPPING_TABLES = [
    0x066E26, 0x08CD58, 0x08CD5C, 0x08CD70, 0x08CD96, 0x08CDA4,
    0x08CDB8, 0x08CDBA, 0x08CDBC, 0x08CDEA, 0x08CE04, 0x08CE18,
    0x08CE34, 0x08CE42, 0x08CE54, 0x08CE68, 0x08CE90, 0x08CEAE,
    0x08CEB6, 0x095678, 0x0956AE, 0x0C59E2, 0x0C6D70, 0x161D7E,
    0x161E9A, 0x161ECA, 0x162214, 0x162630, 0x1630B8, 0x163488,
    0x1F5E08, 0x1F5E1C, 0x1F5E22, 0x1F5E34, 0x1F5E44, 0x1F5E4E,
    0x1F5E5E, 0x1F5E6C, 0x1F5E74, 0x1F6248, 0x1F624E, 0x1F6254,
    0x1F6256, 0x1F625A, 0x1F6260, 0x1F626E, 0x1F6276, 0x1F628A,
    0x1F628E, 0x1F64EE, 0x1F6500, 0x1F650E, 0x1F6778, 0x1F67D2,
    0x1F67DE, 0x1F69F4, 0x1F69FC, 0x1F6A0E, 0x1F6A24, 0x1F6A40,
    0x1F6A44, 0x1F6A48, 0x1F6A50, 0x1F6A60, 0x1F6A66, 0x1F6A70,
    0x1F6A7C, 0x1F7002, 0x1F700C, 0x1F700E, 0x1F7014, 0x1F7136,
    0x1F714A, 0x1F717C, 0x1F7190, 0x1F719E, 0x1F787C, 0x1F78A6,
    0x1F78B6, 0x1F78BE, 0x1F7EA6, 0x1F7EE4, 0x1F7EF4, 0x1F8492,
    0x1F84A0, 0x1F84BE, 0x1F84D2, 0x1F84D8, 0x1F8CDA, 0x1F8CE2,
    0x1F8CEA, 0x1F8D0C, 0x1F8F54, 0x1F8F6A, 0x1F8F78, 0x1F8F80,
    0x1F93D2, 0x1F93F4, 0x1F9408, 0x1F9418, 0x1F9424, 0x1F942E,
    0x1F9B5A, 0x1F9B78, 0x1F9B7A, 0x1F9B7C, 0x1F9B7E, 0x1F9B80,
    0x1F9B82, 0x1F9B84, 0x1F9B86, 0x1F9B88, 0x1F9B8C, 0x1F9B9A,
    0x1F9BB0, 0x1F9BB8, 0x1F9BC4, 0x1F9BCA, 0x1F9BD2, 0x1F9BE4,
    0x1F9BE8, 0x1F9BEA, 0x1F9BF2, 0x1F9C00, 0x1F9C08, 0x1F9C0C,
    0x1F9C14, 0x1F9C20, 0x1F9C30, 0x1F9C3C, 0x1F9C72, 0x1F9C8A,
    0x1F9C98, 0x1FA958, 0x1FA95E, 0x1FA968, 0x1FA96E, 0x1FA98C,
    0x1FA994, 0x1FA9A8, 0x1FA9B6, 0x1FA9BA, 0x1FA9C8, 0x1FA9D6,
    0x1FA9F0, 0x1FA9F4, 0x1FAE28, 0x1FAE2A, 0x1FAE2C, 0x1FAE4A,
    0x1FAE5A, 0x1FAE5E, 0x1FAE62, 0x1FAE7C, 0x1FAE82, 0x1FAE86,
    0x1FAE8E, 0x1FAE94, 0x1FAEAA, 0x1FAEB2, 0x1FB2C8, 0x1FB2D0,
    0x1FB2D2, 0x1FB2D4, 0x1FB2D6, 0x1FB2DA, 0x1FB2E0, 0x1FB2EC,
    0x1FB304, 0x1FB30E, 0x1FB312, 0x1FB316, 0x1FB31A, 0x1FB328,
    0x1FB32A, 0x1FB336, 0x1FB33A, 0x1FB342, 0x1FB34A, 0x1FB34C,
    0x1FB852, 0x1FB858, 0x1FB85A, 0x1FB878, 0x1FB87C, 0x1FB8B6,
    0x1FB8B8, 0x1FB8C6, 0x1FB8CA, 0x1FB8D6, 0x1FB8D8, 0x1FB8DC,
    0x1FB8EE, 0x1FB8F0, 0x1FB908, 0x1FB90E, 0x1FBFB8, 0x1FC062,
    0x1FC064, 0x1FC076, 0x1FC08E, 0x1FC09C, 0x1FC0A8, 0x1FC0B4,
    0x1FC0B8, 0x1FC0BA, 0x1FC0CA, 0x1FC0CC, 0x1FC0D2, 0x1FC0D8,
    0x1FC0DE, 0x1FC0E4, 0x1FC786, 0x1FC79A, 0x1FC7A0, 0x1FC7B6,
    0x1FC7C6, 0x1FC7D0, 0x1FC7E2, 0x1FC7E4, 0x1FC7E6, 0x1FC7F2,
    0x1FC7F6, 0x1FCEC4, 0x1FCEC8, 0x1FCF04, 0x1FCF46, 0x1FCF4E,
    0x1FD0B8,
]


TILE_SOURCES = [
    (0x780, 0x08B602, "level1_tiles_a"),
    (0x780, 0x08BBF0, "level1_tiles_b"),
    (0x780, 0x08C1D8, "level1_tiles_c"),
    (0x780, 0x08C7AA, "level1_tiles_d"),
]

PALETTE_ROWS = [0x05A358, 0x05A378, 0x05A398, 0x05A3B8]

RENDER_FRAMES = [
    (0x08CE54, 0x4780, 0x780),
    (0x1F9C3C, 0x47B4, 0x780),
    (0x1F9BEA, 0x404C, None),
    (0x1F9BE8, 0x403B, None),
]

MAX_MAPPING_FRAMES = 0x60
MAX_PIECE_COUNT = 0x40
MAX_OFFSET = 0x2000


class ObjectError(Exception):
    pass


def read_word(rom, address):
    if address < 0 or address + 2 > len(rom):
        raise ObjectError("word at %06X is outside the ROM" % address)
    return (rom[address] << 8) | rom[address + 1]


def read_signed_word(rom, address):
    value = read_word(rom, address)
    return value - 0x10000 if value & 0x8000 else value


def parse_animation_record(rom, address):
    count = rom[address]
    duration = rom[address + 1]
    if count == 0:
        return {"count": 0, "duration": duration, "frames": []}
    if address + 2 + count > len(rom):
        raise ObjectError("animation record at %06X runs past the ROM" % address)
    return {
        "count": count,
        "duration": duration,
        "frames": list(rom[address + 2:address + 2 + count]),
    }


def decode_animation_table(rom, base, entries):
    if base + 2 * entries > len(rom):
        raise ObjectError("animation table %06X has %d entries past the ROM"
                          % (base, entries))
    scripts = []
    for index in range(entries):
        offset = read_signed_word(rom, base + 2 * index)
        target = base + offset
        if target < 0 or target >= len(rom):
            raise ObjectError("animation table %06X entry %d -> %06X outside the ROM"
                              % (base, index, target & 0xFFFFFFFF))
        record = parse_animation_record(rom, target)
        record["index"] = index
        record["offset"] = offset
        record["address"] = target
        scripts.append(record)
    return scripts


def parse_frame_record(rom, base, frame):
    entry_at = base + 2 * frame
    if entry_at + 2 > len(rom):
        raise ObjectError("mapping table %06X has no frame %d" % (base, frame))
    offset = read_signed_word(rom, entry_at)
    target = base + offset
    if abs(offset) > MAX_OFFSET or target < 0 or target >= len(rom):
        raise ObjectError("frame %d of %06X points outside the ROM" % (frame, base))
    count = rom[target]
    if count & 0x80:
        return {"frame": frame, "offset": offset, "address": target,
                "count": 0, "index": None, "pieces": []}
    pieces = count + 1
    if pieces > MAX_PIECE_COUNT:
        raise ObjectError("frame %d of %06X has %d pieces" % (frame, base, pieces))
    end = target + 2 + 6 * pieces
    if end > len(rom):
        raise ObjectError("frame %d of %06X runs past the ROM" % (frame, base))
    index = rom[target + 1]
    result = []
    for number in range(pieces):
        at = target + 2 + 6 * number
        size = rom[at + 1]
        attr = read_word(rom, at + 2)
        if size > 0x0F:
            raise ObjectError("frame %d of %06X piece %d has size %02X"
                              % (frame, base, number, size))
        if attr >= 0x1000:
            raise ObjectError("frame %d of %06X piece %d has attr %04X"
                              % (frame, base, number, attr))
        result.append({
            "dy": _signed_byte(rom[at]),
            "size": size,
            "attr": attr,
            "flip": rom[at + 4],
            "dx2": _signed_byte(rom[at + 5]),
            "dx": _signed_byte(rom[at + 4]),
        })
    return {"frame": frame, "offset": offset, "address": target,
            "count": pieces, "index": index, "pieces": result}


def _signed_byte(value):
    return value - 0x100 if value & 0x80 else value


def decode_mapping_table(rom, base, limit=MAX_MAPPING_FRAMES):
    frames = []
    for frame in range(limit):
        try:
            frames.append(parse_frame_record(rom, base, frame))
        except ObjectError as error:
            return frames, str(error)
    return frames, "limit reached"


def piece_tiles(piece, tile_base):
    attribute = piece["attr"] + tile_base
    return {
        "tile": attribute & 0x7FF,
        "palette": (attribute >> 13) & 3,
        "hflip": bool(attribute & 0x0800),
        "width": ((piece["size"] >> 2) & 3) + 1,
        "height": (piece["size"] & 3) + 1,
    }


def sprite_entry(piece, tile_base, screen_x, screen_y, flags):
    """Reproduce 0x005050 for one piece; returns the four attribute words."""
    dy = piece["dy"]
    if flags & 0x40:
        dy = -dy - (((piece["flip"] & 3) + 1) * 8)
    y = (screen_y + dy) & 0x3FF
    attribute = piece["attr"] + tile_base
    if not (flags & 0x10):
        attribute |= 0x8000
    if flags & 0x80:
        attribute ^= 0x0800
        dx = piece["dx2"]
    else:
        dx = piece["dx"]
    if flags & 0x40:
        attribute |= 0x1000
    x = (screen_x + dx) & 0x1FF
    if x == 0 and not (flags & 0x20):
        x = 1
    return y, piece["size"], attribute & 0xFFFF, x


def render_frame(rom, frame, tile_base, region, out_path, scale=2):
    pieces = []
    for piece in frame["pieces"]:
        info = piece_tiles(piece, tile_base)
        pieces.append((piece, info))
    left = min(p["dx"] for p, _ in pieces)
    top = min(p["dy"] for p, _ in pieces)
    right = max(p["dx"] + i["width"] * TILE_WIDTH for p, i in pieces)
    bottom = max(p["dy"] + i["height"] * TILE_HEIGHT for p, i in pieces)
    margin = 4
    width = (right - left) + 2 * margin
    height = (bottom - top) + 2 * margin
    image = bytearray(width * height * 3)
    background = bytes((24, 24, 24))
    for offset in range(0, len(image), 3):
        image[offset:offset + 3] = background
    palette = tiles.grey_ramp()
    sprite_palettes = [palette] * 4
    try:
        sprite_palettes = [tiles.rom_palette(rom, address) for address in PALETTE_ROWS]
    except tiles.GfxError:
        sprite_palettes = [palette] * 4
    tile_data = None
    if region is not None:
        tile_data = region["data"]
    tiled = 0
    rectangles = 0
    for number, (piece, info) in enumerate(pieces):
        ox = piece["dx"] - left + margin
        oy = piece["dy"] - top + margin
        tiles_at = [(info["tile"] + column * info["height"] + row)
                    for row in range(info["height"])
                    for column in range(info["width"])]
        covered = tile_data is not None and all(
            (tile - region["start"]) * TILE_BYTES + TILE_BYTES <= len(tile_data)
            and tile >= region["start"] for tile in tiles_at)
        if not covered:
            rectangles += 1
            colour = _piece_colour(number)
            _fill(image, width, ox, oy, info["width"] * TILE_WIDTH,
                  info["height"] * TILE_HEIGHT, colour)
            _outline(image, width, ox, oy, info["width"] * TILE_WIDTH,
                     info["height"] * TILE_HEIGHT, bytes((255, 255, 255)))
            continue
        tiled += 1
        for row in range(info["height"]):
            for column in range(info["width"]):
                tile = info["tile"] + column * info["height"] + row
                offset = (tile - region["start"]) * TILE_BYTES
                tile_pixels = tiles.decode_tile(tile_data, offset)
                _draw_tile(image, width, ox + column * TILE_WIDTH,
                           oy + row * TILE_HEIGHT, tile_pixels,
                           sprite_palettes[info["palette"]], info["hflip"])
    png.write_rgb(out_path, width * scale, height * scale,
                  _scale(image, width, height, scale))
    return width * scale, height * scale, tiled, rectangles


def _piece_colour(number):
    return bytes((80 + (number * 53) % 160, 80 + (number * 97) % 160,
                  80 + (number * 31) % 160))


def _draw_tile(image, width, left, top, pixels, palette, hflip):
    for y in range(TILE_HEIGHT):
        for x in range(TILE_WIDTH):
            colour_index = pixels[y][TILE_WIDTH - 1 - x if hflip else x]
            if colour_index == 0:
                continue
            at = ((top + y) * width + left + x) * 3
            image[at:at + 3] = palette[colour_index]


def _fill(image, width, left, top, w, h, colour):
    for y in range(top, top + h):
        for x in range(left, left + w):
            at = (y * width + x) * 3
            image[at:at + 3] = colour


def _outline(image, width, left, top, w, h, colour):
    for x in range(left, left + w):
        for y in (top, top + h - 1):
            at = (y * width + x) * 3
            image[at:at + 3] = colour
    for y in range(top, top + h):
        for x in (left, left + w - 1):
            at = (y * width + x) * 3
            image[at:at + 3] = colour


def _scale(image, width, height, scale):
    if scale == 1:
        return image
    out = bytearray(width * scale * height * scale * 3)
    stride = width * scale * 3
    for y in range(height):
        row = image[y * width * 3:(y + 1) * width * 3]
        expanded = bytearray()
        for x in range(width):
            pixel = row[x * 3:x * 3 + 3]
            expanded.extend(pixel * scale)
        for sy in range(scale):
            start = (y * scale + sy) * stride
            out[start:start + stride] = expanded
    return out


def load_region(rom, source, start):
    blob = decompress.decode(rom, "enigma", source)
    return {"start": start, "data": blob["data"], "source": source, "name": None}


def build(rom, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    for name in os.listdir(out_dir):
        if name.startswith("frame_") and name.endswith(".png"):
            os.remove(os.path.join(out_dir, name))

    animation_lines = []
    animation_lines.append("# object animation scripts: table, animation index, frames, duration, frame ids")
    script_count = 0
    frame_ids = 0
    for base, entries, source in ANIMATION_TABLES:
        scripts = decode_animation_table(rom, base, entries)
        animation_lines.append("table=%06X entries=%d count_from=%s" % (base, entries, source))
        for record in scripts:
            script_count += 1
            frame_ids += record["count"]
            ids = ",".join("%02X" % value for value in record["frames"])
            animation_lines.append(
                "script=%06X:%02X count=%d duration=%d offset=%04X ids=%s"
                % (base, record["index"], record["count"], record["duration"],
                   record["offset"] & 0xFFFF, ids or "-"))
    animation_text = "\n".join(animation_lines) + "\n"

    mapping_lines = []
    mapping_lines.append("# sprite mapping frames: one 'frame' line per frame and one 'piece' line per piece")
    frame_count = 0
    piece_count = 0
    for base in MAPPING_TABLES:
        frames, reason = decode_mapping_table(rom, base)
        if not frames:
            raise ObjectError("mapping table %06X has no decodable frame (%s)"
                              % (base, reason))
        mapping_lines.append("table=%06X frames=%d stop=%s"
                             % (base, len(frames), reason.replace(" ", "_")))
        for frame in frames:
            frame_count += 1
            if frame["count"] == 0:
                mapping_lines.append("frame=%06X:%02X count=0 index=- empty"
                                     % (base, frame["frame"]))
                continue
            mapping_lines.append("frame=%06X:%02X count=%d index=%02X"
                                 % (base, frame["frame"], frame["count"], frame["index"]))
            for number, piece in enumerate(frame["pieces"]):
                info = piece_tiles(piece, 0)
                piece_count += 1
                mapping_lines.append(
                    "piece=%06X:%02X:%02d dy=%d size=%02X attr=%04X flip=%02X dx=%d "
                    "dx2=%d tiles=%dx%d"
                    % (base, frame["frame"], number, piece["dy"], piece["size"],
                       piece["attr"], piece["flip"], piece["dx"], piece["dx2"],
                       info["width"], info["height"]))
    mapping_text = "\n".join(mapping_lines) + "\n"

    with open(os.path.join(out_dir, "animations.txt"), "w") as handle:
        handle.write(animation_text)
    with open(os.path.join(out_dir, "mappings.txt"), "w") as handle:
        handle.write(mapping_text)

    regions = {}
    rendered = []
    for base, tile_base, region_start in RENDER_FRAMES:
        region = None
        if region_start is not None:
            key = region_start
            if key not in regions:
                for start, source, name in TILE_SOURCES:
                    if start == region_start:
                        loaded = load_region(rom, source, start)
                        loaded["name"] = name
                        regions[key] = loaded
                        break
            region = regions.get(key)
        frames, _ = decode_mapping_table(rom, base)
        for frame in frames:
            if frame["count"] == 0:
                continue
            name = "frame_%06X_%02X.png" % (base, frame["frame"])
            width, height, tiled, rectangles = render_frame(
                rom, frame, tile_base, region, os.path.join(out_dir, name))
            rendered.append({
                "file": name,
                "table": "%06X" % base,
                "frame": frame["frame"],
                "tile_base": "%04X" % tile_base,
                "tiles": region["name"] if region else None,
                "tiled_pieces": tiled,
                "rectangle_pieces": rectangles,
                "width": width,
                "height": height,
                "pieces": frame["count"],
            })

    index = {
        "animation_tables": len(ANIMATION_TABLES),
        "animation_scripts": script_count,
        "animation_frame_ids": frame_ids,
        "mapping_tables": len(MAPPING_TABLES),
        "mapping_frames": frame_count,
        "mapping_pieces": piece_count,
        "rendered": len(rendered),
        "sha256": {
            "animations.txt": hashlib.sha256(animation_text.encode()).hexdigest(),
            "mappings.txt": hashlib.sha256(mapping_text.encode()).hexdigest(),
        },
        "frames": rendered,
        "palette_rows": ["%06X" % address for address in PALETTE_ROWS],
        "tile_regions": [
            {"start": "%03X" % start, "source": "%06X" % source, "name": name}
            for start, source, name in TILE_SOURCES
        ],
    }
    with open(os.path.join(out_dir, "index.json"), "w") as handle:
        json.dump(index, handle, indent=1, sort_keys=True)
        handle.write("\n")
    return index


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--rom", default="rom/ristar.md")
    parser.add_argument("--out", default="build/assets/objects")
    args = parser.parse_args(argv)
    with open(args.rom, "rb") as handle:
        rom = handle.read()
    index = build(rom, args.out)
    print("animations tables=%d scripts=%d"
          % (index["animation_tables"], index["animation_scripts"]))
    print("mappings tables=%d frames=%d pieces=%d"
          % (index["mapping_tables"], index["mapping_frames"],
             index["mapping_pieces"]))
    print("rendered frames=%d" % index["rendered"])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
