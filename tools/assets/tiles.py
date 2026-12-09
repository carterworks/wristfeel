#!/usr/bin/env python3
"""Decode Ristar's compressed tile graphics and write one PNG sheet per blob.

Tile layout (verified against the game's video memory)
------------------------------------------------------
A tile is 32 bytes, eight rows of four bytes.  Each byte holds two pixels:
the high nibble is the left pixel of the pair and the low nibble the right
one.  A tile therefore covers 8x8 pixels with colour indices 0..15.  This is
the layout the game's own renderer reads from VRAM (``vaddr = tile*32 +
y*4 + x/2``), and the check compares decoded blobs byte for byte with the
video memory a frame after the load.

The pivot of this task
----------------------
The first study called the tables at ``00163726``, ``001856B4``,
``0007FA0E`` and ``0007FA36`` "level tile set tables".  They are not tile
graphics: their blobs decode to 16-bit tile maps (``8005 8005 ...``), tile
index lists and level layout data.  The tile graphics are the blobs that the
game actually uploads to VRAM, and those are in the sprite-tile table
``0008A418``, the two title-card entries of ``001290B2`` and the static
sources ``001FE000``, ``001FE34E``, ``001FE8AC``, ``0006BF1C`` and
``00129162``.  ``tests/assets/check_assets.py`` already verifies the
decompressor for every blob; this tool only adds the pixel decoding.
"""

import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import decompress
import list_assets
import png

TILE_BYTES = 32
TILE_WIDTH = 8
TILE_HEIGHT = 8
TILES_PER_ROW = 16
COLOURS = 16


class GfxError(Exception):
    pass


GRAPHICS = [
    {
        "address": 0x001FE000,
        "name": "ascii_font",
        "table": "static",
        "index": None,
        "evidence": "0x00EFBA decompresses it to 0xFF6500 and DMA uploads it; "
                    "the sheet reads 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "palette": "rom",
        "palette_address": 0x00E37E,
    },
    {
        "address": 0x001FE34E,
        "name": "story_font",
        "table": "static",
        "index": None,
        "evidence": "0x00F02E decompresses it to 0xFF7000; VRAM 0xF000 at "
                    "idle frame 215 equals it exactly",
        "palette": "grey",
    },
    {
        "address": 0x001FE8AC,
        "name": "sega_logo",
        "table": "static",
        "index": None,
        "evidence": "0x007E3A decompresses it to 0xFF0000 for the SEGA logo; "
                    "the sheet spells SEGA",
        "palette": "rom",
        "palette_address": 0x00E3DE,
    },
    {
        "address": 0x0006BF1C,
        "name": "story_forest_background",
        "table": "static",
        "index": None,
        "evidence": "jsr 0x004BBE at 0x0550B4/0x055216; 196 of its 197 tiles "
                    "are in VRAM at idle frames 760..1380",
        "palette": "rom",
        "palette_address": 0x005A358,
    },
    {
        "address": 0x00129EDE,
        "name": "level_card_art_tiles_a",
        "table": 0x001290B2,
        "index": 0,
        "evidence": "table 0x001290B2[0]; 0x01408C decompresses it to "
                    "0xFF0000 and uploads it as a level title card",
        "palette": "grey",
    },
    {
        "address": 0x0012BBEA,
        "name": "level_card_art_tiles_b",
        "table": 0x001290B2,
        "index": 1,
        "evidence": "table 0x001290B2[1]; used with the title-card uploader; "
                    "half of its tiles appear in VRAM at frame 1740",
        "palette": "grey",
    },
    {
        "address": 0x00129162,
        "name": "title_logo_art_tiles",
        "table": "static",
        "index": None,
        "evidence": "jsr 0x004BBE at 0x01411A; its tiles appear in VRAM at "
                    "the title-card frames",
        "palette": "grey",
    },
    {
        "address": 0x00178032,
        "name": "unclassified_tiles_178032",
        "table": "static",
        "index": None,
        "evidence": "jsr 0x004BBE at 0x00990C; rendered as packed tiles it is "
                    "a repeated scrolling-layer pattern, so it is kept as an "
                    "unclassified tile-shaped blob",
        "palette": "grey",
    },
    {
        "address": 0x000924C6,
        "name": "sprite_tiles_924C6",
        "table": "static",
        "index": None,
        "evidence": "jsr 0x004BBE at 0x056850 to 0xFF1000; sheet shows "
                    "terrain/object pieces; no VRAM frame match",
        "palette": "grey",
    },
    {
        "address": 0x000927D8,
        "name": "sprite_tiles_927D8",
        "table": "static",
        "index": None,
        "evidence": "jsr 0x004BBE at 0x0569E0 to 0xFF1000; sheet shows "
                    "terrain/object pieces; no VRAM frame match",
        "palette": "grey",
    },
    {
        "address": 0x00066A52,
        "name": "sprite_tiles_66A52",
        "table": "static",
        "index": None,
        "evidence": "jsr 0x004BBE at 0x056B0A; sheet shows object pieces; "
                    "no VRAM frame match",
        "palette": "grey",
    },
    {
        "address": 0x00092BB6,
        "name": "sprite_tiles_92BB6",
        "table": "static",
        "index": None,
        "evidence": "deferred start 0x004C24 at 0x052214; sheet shows "
                    "terrain/object pieces; no VRAM frame match",
        "palette": "grey",
    },
    {
        "address": 0x0008A440,
        "name": "extra_tiles_a",
        "table": 0x0008A418,
        "index": 0,
        "evidence": "table 0x0008A418[0]; decodes to 45 tiles, but no VRAM "
                    "match was found in the sampled movies, so the frame and "
                    "destination are unknown",
        "palette": "grey",
    },
    {
        "address": 0x0008B602,
        "name": "level1_tiles_a",
        "table": 0x0008A418,
        "index": 6,
        "evidence": "table 0x0008A418[6]; 0x055E68 deferred decompression to "
                    "0xFFB000; VRAM 0xF000 at level1 frame 802 equals it",
        "palette": "rom",
        "palette_address": 0x005A358,
    },
    {
        "address": 0x0008BBF0,
        "name": "level1_tiles_b",
        "table": 0x0008A418,
        "index": 7,
        "evidence": "table 0x0008A418[7]; VRAM 0xF000 at level1 frame 812 "
                    "equals it",
        "palette": "rom",
        "palette_address": 0x005A358,
    },
    {
        "address": 0x0008C1D8,
        "name": "level1_tiles_c",
        "table": 0x0008A418,
        "index": 8,
        "evidence": "table 0x0008A418[8]; VRAM 0xF000 at level1 frame 818 "
                    "equals it",
        "palette": "rom",
        "palette_address": 0x005A358,
    },
    {
        "address": 0x0008C7AA,
        "name": "level1_tiles_d",
        "table": 0x0008A418,
        "index": 9,
        "evidence": "table 0x0008A418[9]; VRAM 0xF000 at level1 frame 822 "
                    "equals it",
        "palette": "rom",
        "palette_address": 0x005A358,
    },
]


VERIFY = [
    {"address": 0x0006BF1C, "movie": "level1", "frame": 760,
     "vram": 0x6420, "bytes": 6304},
    {"address": 0x0008B602, "movie": "level1", "frame": 802,
     "vram": 0xF000, "bytes": 2240},
    {"address": 0x0008BBF0, "movie": "level1", "frame": 812,
     "vram": 0xF000, "bytes": 2240},
    {"address": 0x0008C1D8, "movie": "level1", "frame": 818,
     "vram": 0xF000, "bytes": 2176},
    {"address": 0x0008C7AA, "movie": "level1", "frame": 822,
     "vram": 0xF000, "bytes": 2176},
    {"address": 0x00129EDE, "movie": "level1", "frame": 1740,
     "vram": 0x3860, "bytes": 11296},
    {"address": 0x001FE34E, "movie": "idle", "frame": 215,
     "vram": 0xF000, "bytes": 2688},
    {"address": 0x001FE000, "movie": "idle", "frame": 215,
     "vram": 0x0760, "bytes": 816},
    {"address": 0x0006BF1C, "movie": "idle", "frame": 1460,
     "vram": 0x4B00, "bytes": 6272},
]


def md_colour(word):
    red = (word >> 1) & 7
    green = (word >> 5) & 7
    blue = (word >> 9) & 7
    return (red * 255 // 7, green * 255 // 7, blue * 255 // 7)


def grey_ramp():
    return [bytes((value * 17, value * 17, value * 17)) for value in range(16)]


def rom_palette(rom, address):
    if address + 2 * COLOURS > len(rom):
        raise GfxError("palette %06X runs past the ROM" % address)
    words = [
        (rom[address + 2 * index] << 8) | rom[address + 2 * index + 1]
        for index in range(COLOURS)
    ]
    return [bytes(md_colour(word)) for word in words]


def decode_tile(data, offset):
    """Return the 8x8 colour indices of one packed 4bpp tile."""
    if offset + TILE_BYTES > len(data):
        raise GfxError("tile at %d runs past the blob" % offset)
    tile = []
    for y in range(TILE_HEIGHT):
        row = []
        for byte in data[offset + y * 4:offset + y * 4 + 4]:
            row.append(byte >> 4)
            row.append(byte & 0x0F)
        tile.append(row)
    return tile


def decode_blob(data):
    tiles = []
    for offset in range(0, len(data) - TILE_BYTES + 1, TILE_BYTES):
        tiles.append(decode_tile(data, offset))
    return tiles


def sheet_image(tiles, palette, scale=2, gap=1):
    rows = (len(tiles) + TILES_PER_ROW - 1) // TILES_PER_ROW
    cell = TILE_WIDTH * scale
    width = TILES_PER_ROW * (cell + gap) + gap
    height = rows * (cell + gap) + gap
    image = bytearray(width * height * 3)
    background = bytes((48, 48, 48))
    for offset in range(0, len(image), 3):
        image[offset:offset + 3] = background
    for index, tile in enumerate(tiles):
        column = index % TILES_PER_ROW
        row = index // TILES_PER_ROW
        left = gap + column * (cell + gap)
        top = gap + row * (cell + gap)
        for y in range(TILE_HEIGHT):
            for x in range(TILE_WIDTH):
                colour = palette[tile[y][x]]
                for sy in range(scale):
                    start = ((top + y * scale + sy) * width
                             + left + x * scale) * 3
                    for sx in range(scale):
                        image[start + sx * 3:start + sx * 3 + 3] = colour
    return width, height, bytes(image)


def build(rom, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    for name in os.listdir(out_dir):
        if name.startswith("tiles_") and name.endswith(".png"):
            os.remove(os.path.join(out_dir, name))
    manifest = {
        "tile_layout": {
            "bytes_per_tile": TILE_BYTES,
            "width": TILE_WIDTH,
            "height": TILE_HEIGHT,
            "pixels_per_byte": 2,
            "pixel_order": "high nibble is the left pixel",
            "colors": COLOURS,
        },
        "conversion": "packed 4bpp colour indices, no palette baked into the blob",
        "blobs": [],
    }
    for item in GRAPHICS:
        address = item["address"]
        try:
            data = decompress.decompress_enigma(rom, address)[0]
        except decompress.AssetError as error:
            raise GfxError("blob %06X: %s" % (address, error))
        if item["palette"] == "rom":
            palette = rom_palette(rom, item["palette_address"])
            palette_source = {
                "kind": "rom",
                "address": "0x%06x" % item["palette_address"],
                "evidence": "first 16 colours of the level/UI palette the "
                            "game pairs with this table",
            }
        else:
            palette = grey_ramp()
            palette_source = {
                "kind": "grey_ramp",
                "evidence": "no per-blob palette mapping is documented, so "
                            "the sheet uses the neutral 16-step grey ramp",
            }
        tiles = decode_blob(data)
        width, height, pixels = sheet_image(tiles, palette)
        filename = "tiles_%06X_%s.png" % (address, item["name"])
        png.write_rgb(os.path.join(out_dir, filename), width, height, pixels)
        loads = [
            {
                "movie": entry["movie"],
                "frame": entry["frame"],
                "address": "0x%04x" % entry["vram"],
                "bytes": entry["bytes"],
            }
            for entry in VERIFY if entry["address"] == address
        ]
        manifest["blobs"].append({
            "address": "0x%06x" % address,
            "name": item["name"],
            "table": ("0x%06x" % item["table"]
                      if isinstance(item["table"], int) else item["table"]),
            "index": item["index"],
            "bytes": len(data),
            "tiles": len(tiles),
            "remainder_bytes": len(data) % TILE_BYTES,
            "sheet": filename,
            "palette": palette_source,
            "vram_loads": loads,
            "evidence": item["evidence"],
        })
    manifest["verification"] = [
        {
            "address": "0x%06x" % entry["address"],
            "movie": entry["movie"],
            "frame": entry["frame"],
            "vram": "0x%04x" % entry["vram"],
            "bytes": entry["bytes"],
        }
        for entry in VERIFY
    ]
    with open(os.path.join(out_dir, "manifest.json"), "w",
              encoding="utf-8") as handle:
        json.dump(manifest, handle, indent=2)
        handle.write("\n")
    return manifest


def main(argv):
    parser = argparse.ArgumentParser(
        description="decode Ristar tile graphics into PNG sheets"
    )
    parser.add_argument("--rom", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
    except OSError as error:
        print("tiles: error: %s" % error, file=sys.stderr)
        return 1

    try:
        manifest = build(rom, args.out)
    except (GfxError, OSError) as error:
        print("tiles: error: %s" % error, file=sys.stderr)
        return 1

    for blob in manifest["blobs"]:
        print("%s %-28s tiles=%-4d %s" % (
            blob["address"], blob["name"], blob["tiles"], blob["sheet"]))
    print("tiles: blobs=%d sheets=%s" % (
        len(manifest["blobs"]), os.path.join(args.out, "manifest.json")))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
