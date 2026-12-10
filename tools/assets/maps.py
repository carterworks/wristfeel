#!/usr/bin/env python3
"""Decode the tile formats a Ristar level load consumes.

Formats
-------

span dictionary (routine 0x0049CC)
    A word stream that fills a 0x600-byte work-RAM table.  The consumer
    0x004916 treats the table as 256 pairs of bytes: the first byte is the
    number of bits a code occupies in the following bit stream, the second is
    a token whose low nibble is a 4-bit pixel colour and whose high nibble is
    a run length minus one.  The mechanical decoder is in decompress.py; this
    module presents the table as a grid.

4bpp tile graphics (routine 0x004916)
    The source starts with a 16-bit header: bit 15 XORs each 32-bit word with
    the previous running value, and the low 13 bits times eight are the number
    of 32-bit words the routine writes to the VDP data port.  The rest is a
    span dictionary followed by a bit stream.  A code that peeks as 8 bits
    >= 0xFC is an escape: it occupies 6 bits, then a 7-bit literal token
    follows and the escape consumes 13 bits in all.  Every other code reads
    its length from the dictionary and consumes that many bits.  A token emits
    (high nibble + 1) copies of its low nibble; every eight nibbles make one
    32-bit word (two 16-bit pixels words), i.e. one 8-pixel 4bpp row.

block layout (tables 0x188796 and 0x163726)
    0x188796 is a row-run stream: a pair (count-1, rows-1) followed by count
    bytes, repeated down rows-1+1 rows of a 64-byte row, with the next pair
    continuing at the next row.  The 0x200-byte result is a 64x8 grid of
    256x256-pixel block numbers (0 = empty, 1..63 = a block).
    0x163726 is an Enigma blob of 0x200-byte blocks; each block is a 16x16
    grid of 16-bit tilemap words (8x8-tile index plus flip/palette bits).
"""

import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import decompress

BLOCK_MAP_SIZE = 0x200
BLOCK_ROW_BYTES = 0x40
BLOCK_WORDS = 0x200
BLOCK_TILES = 16
SPAN_TABLE_SIZE = 0x600
SPAN_ENTRIES = 256
TILE_WRITE_BYTES = 4
TILE_PIXELS = 8


def decode_rowrun(rom, source):
    data = bytearray(BLOCK_MAP_SIZE)
    if source + 2 > len(rom):
        raise decompress.AssetError("row-run stream runs past the ROM")
    count = rom[source] + 1
    rows = rom[source + 1] + 1
    position = source + 2
    for row in range(rows):
        if row >= BLOCK_MAP_SIZE // BLOCK_ROW_BYTES:
            raise decompress.AssetError("row-run stream fills too many rows")
        if position + count > len(rom):
            raise decompress.AssetError("row-run data runs past the ROM")
        start = row * BLOCK_ROW_BYTES
        data[start:start + count] = rom[position:position + count]
        position += count
    return bytes(data), position - source


def decode_span_table(rom, source):
    data, compressed, extent = decompress.decompress_span(rom, source)
    table = data[0xFA00:0xFA00 + SPAN_TABLE_SIZE]
    entries = [
        {"code": index, "bits": table[2 * index], "token": table[2 * index + 1]}
        for index in range(SPAN_ENTRIES)
    ]
    grid = [
        [
            "%02X%02X" % (table[2 * (row * 32 + column)],
                          table[2 * (row * 32 + column) + 1])
            for column in range(32)
        ]
        for row in range(24)
    ]
    return {
        "source": "%06X" % source,
        "compressed": compressed,
        "extent": extent,
        "table": table.hex(),
        "grid": grid,
        "entries": entries,
    }


def _mask(bits):
    return (1 << bits) - 1


class _BitReader:
    def __init__(self, rom, position):
        self.rom = rom
        self.position = position
        self.word = (rom[position] << 8) | rom[position + 1]
        self.position += 2
        self.bits_left = 16

    def peek(self, count):
        if count > self.bits_left:
            raise decompress.AssetError("bit read past the reservoir")
        return (self.word >> (self.bits_left - count)) & _mask(count)

    def consume(self, count):
        while count > 0:
            step = min(count, self.bits_left)
            self.bits_left -= step
            count -= step
            if self.bits_left < 9:
                if self.position >= len(self.rom):
                    raise decompress.AssetError("bit stream runs past the ROM")
                self.bits_left += 8
                self.word = ((self.word & 0xFF) << 8) | self.rom[self.position]
                self.position += 1


def decode_tile_graphics(rom, source):
    if source + 2 > len(rom):
        raise decompress.AssetError("tile header runs past the ROM")
    header = (rom[source] << 8) | rom[source + 1]
    xor_mode = bool(header & 0x8000)
    writes = ((header * 8) & 0xFFFF)
    table = decode_span_table(rom, source + 2)
    dictionary = bytes.fromhex(table["table"])
    reader = _BitReader(rom, source + 2 + table["compressed"])

    running = 0
    accumulator = 0
    nibbles_left = 8
    rows = []
    words = []
    while len(rows) < writes:
        code = reader.peek(8)
        if code >= 0xFC:
            reader.consume(6)
            token = reader.peek(7)
            reader.consume(7)
        else:
            bits = dictionary[code * 2]
            if bits == 0:
                raise decompress.AssetError(
                    "dictionary entry %d has no bit length" % code)
            reader.consume(bits)
            token = dictionary[code * 2 + 1]
        run = (token >> 4) + 1
        value = token & 0xF
        for _ in range(run):
            accumulator = ((accumulator << 4) | value) & 0xFFFFFFFF
            nibbles_left -= 1
            if nibbles_left == 0:
                if xor_mode:
                    running ^= accumulator
                else:
                    running = accumulator
                rows.append("%08X" % running)
                words.append("%04X%04X" % ((running >> 16) & 0xFFFF,
                                           running & 0xFFFF))
                if len(rows) >= writes:
                    break
                accumulator = 0
                nibbles_left = 8
    pixels = []
    for row_index, row in enumerate(rows):
        values = [int(row[index], 16) for index in range(8)]
        pixels.append(values)
    tiles = []
    for tile_index in range(len(pixels) // TILE_PIXELS):
        tiles.append(pixels[tile_index * TILE_PIXELS:(tile_index + 1) * TILE_PIXELS])
    return {
        "source": "%06X" % source,
        "header": "%04X" % header,
        "xor": xor_mode,
        "longwords": writes,
        "bytes": writes * TILE_WRITE_BYTES,
        "rows": rows,
        "words": words,
        "pixels": pixels,
        "tiles": tiles,
        "consumed": reader.position - source,
    }


def decode_block_layout(rom, block_map_source, block_definitions_source):
    block_map, consumed = decode_rowrun(rom, block_map_source)
    blocks = decompress.decode(rom, "enigma", block_definitions_source)["data"]
    count = len(blocks) // BLOCK_WORDS
    grid = [
        list(block_map[row * BLOCK_ROW_BYTES:(row + 1) * BLOCK_ROW_BYTES])
        for row in range(BLOCK_MAP_SIZE // BLOCK_ROW_BYTES)
    ]
    tile_rows = []
    for block_row in range(BLOCK_MAP_SIZE // BLOCK_ROW_BYTES):
        for tile_row in range(BLOCK_TILES):
            line = []
            for block_column in range(BLOCK_ROW_BYTES):
                block = grid[block_row][block_column]
                if block == 0 or block > count:
                    line.extend([0] * BLOCK_TILES)
                    continue
                offset = (block - 1) * BLOCK_WORDS + tile_row * BLOCK_TILES * 2
                for tile_column in range(BLOCK_TILES):
                    word_at = offset + tile_column * 2
                    line.append((blocks[word_at] << 8) | blocks[word_at + 1])
            tile_rows.append(line)
    return {
        "block_map_source": "%06X" % block_map_source,
        "block_map_consumed": consumed,
        "block_definitions_source": "%06X" % block_definitions_source,
        "block_definitions_bytes": len(blocks),
        "blocks": count,
        "block_grid": grid,
        "tile_grid": tile_rows,
    }


def maybe_write_png(path, tile_list):
    try:
        import png
        import tiles as tile_tools
    except ImportError:
        return False
    if not (hasattr(png, "write_rgb") and hasattr(tile_tools, "sheet_image")
            and hasattr(tile_tools, "grey_ramp")):
        return False
    width, height, pixels = tile_tools.sheet_image(tile_list,
                                                   tile_tools.grey_ramp())
    png.write_rgb(path, width, height, pixels)
    return True


def _write_json(path, document):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        json.dump(document, handle, indent=1, sort_keys=True)
        handle.write("\n")


def main(argv):
    parser = argparse.ArgumentParser(
        description="decode Ristar span tables, tile graphics and level layouts")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--level", type=int, default=None,
                        help="main level index 0..20 for the block layout")
    parser.add_argument("--expanded", action="store_true",
                        help="include the expanded 16x16 block tile grid")
    parser.add_argument("--span", action="append", default=[],
                        help="extra span source address")
    parser.add_argument("--tiles", action="append", default=[],
                        help="extra 0x004916 tile source address")
    parser.add_argument("--static-spans", action="store_true",
                        help="decode the four static span sources")
    parser.add_argument("--special", type=int, default=None,
                        help="decode one 0xF2C6 special-stage map 0..13")
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
    except OSError as error:
        print("maps: error: %s" % error, file=sys.stderr)
        return 1

    try:
        for text in args.span:
            source = int(text, 0)
            document = decode_span_table(rom, source)
            _write_json(os.path.join(args.out, "span_%06X.json" % source),
                        document)
        for text in args.tiles:
            source = int(text, 0)
            document = decode_tile_graphics(rom, source)
            _write_json(os.path.join(args.out, "tiles_%06X.json" % source),
                        document)
            maybe_write_png(os.path.join(args.out, "tiles_%06X.png" % source),
                            document["tiles"])
        if args.static_spans:
            for source in (0x8E678, 0x1E30B6, 0x1E78B2, 0x1ED42E):
                document = decode_span_table(rom, source)
                _write_json(os.path.join(args.out, "span_%06X.json" % source),
                            document)
                document = decode_tile_graphics(rom, source)
                _write_json(os.path.join(args.out, "tiles_%06X.json" % source),
                            document)
                maybe_write_png(os.path.join(args.out,
                                             "tiles_%06X.png" % source),
                                document["tiles"])
        if args.special is not None:
            if args.special < 0 or args.special >= 14:
                raise ValueError("special stage must be 0..13")
            source = int.from_bytes(rom[0xF2C6 + 4 * args.special:
                                        0xF2C6 + 4 * args.special + 4], "big")
            try:
                document = decode_tile_graphics(rom, source)
            except decompress.AssetError as error:
                document = {"special": args.special,
                            "source": "%06X" % source,
                            "error": str(error)}
            document["special"] = args.special
            _write_json(os.path.join(args.out, "special_%02d.json" % args.special),
                        document)
            if "tiles" in document:
                maybe_write_png(os.path.join(args.out,
                                             "special_%02d.png" % args.special),
                                document["tiles"])
        if args.level is not None:
            import levels
            block_map, block_definitions = levels.layout_sources(rom, args.level)
            document = decode_block_layout(rom, block_map, block_definitions)
            document["level"] = args.level
            if not args.expanded:
                document.pop("tile_grid", None)
            _write_json(os.path.join(args.out, "level_%02d_blocks.json" % args.level),
                        document)
    except (decompress.AssetError, ValueError) as error:
        print("maps: error: %s" % error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
