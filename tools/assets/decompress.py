#!/usr/bin/env python3
"""Decode the data formats used by Ristar's asset loader.

Formats
-------

enigma (routine 0x004BBE, resumable copy at 0x004C3E)
    A bit stream is read most significant bit first; a control byte supplies
    eight bits and a new one is fetched when it runs out.  Operand bytes are
    read straight from the stream and do not disturb the bit reservoir.

        1                 literal: the next byte is copied to the output.
        0 1               long match: the next two bytes are a 16-bit word,
                          low byte first.  Zero ends the block.  The word
                          shifted right by 3 is 0x2000 - distance, and its low
                          three bits are a length code: nonzero means code + 2
                          bytes; zero means one more byte follows and the
                          length is byte + 1.
        0 0               short match: two more bits (most significant first)
                          are the length code minus 2, and the next byte is
                          0x100 - distance.  Length is code + 2.

    Copies run byte by byte and may overlap the output, so a match repeats
    bytes it is still producing.  Distances are 1..0x2000 (long) and 1..0x100
    (short), lengths 1..256.  The stream is the public Sega Enigma format.

span (routine 0x0049CC)
    A tile-index span filler.  A byte >= 0x80 selects a tile index (0xFF
    ends the stream); a byte < 0x80 is a run command for the current tile:

        low nibble 0..8   the run covers 1 << (8 - nibble) words; the next
                         byte is shifted left by (8 - nibble), doubled modulo
                         16 bits and used as the word offset.  Nibble 8 means
                         one word at the byte's word offset.
        low nibble 9..15  the 68000 masks the shift count to 63, so the run
                         becomes a 65536-word fill of the 16-bit address
                         space; the following byte is consumed and ignored.

    A command byte's bits 6..4 are ORed into the tile index bits 6..4, and
    its low nibble becomes tile bits 11..8; the previous tile's low nibble
    is kept.  Run offsets are 16-bit quantities that the 68000 sign-extends
    for the address: 0x8000..0xFFFF move backwards from the destination.
    The destination is work RAM at 0xFFFFFA00 (the map staging buffer), so
    only writes whose 24-bit address is 0xE00000..0xFFFFFF reach memory;
    writes that land in ROM are ignored by the bus, and this extractor models
    only work-RAM writes.  The buffer is
    0x600 bytes, which is why a full fill command leaves 0x8600 bytes of RAM
    changed: 0xFA00..0xFFFF and 0x7A00..0xF9FE.
"""

import argparse
import os
import sys

WORK_RAM_SIZE = 0x10000
ENIGMA_MAX_OUTPUT = 1 << 20


class AssetError(Exception):
    pass


class BitReader:
    def __init__(self, rom, position):
        self.rom = rom
        self.position = position
        self.byte_value = 0
        self.bits_left = 0

    def next_byte(self):
        if self.position >= len(self.rom):
            raise AssetError("stream runs past the end of the ROM")
        value = self.rom[self.position]
        self.position += 1
        return value

    def bit(self):
        if self.bits_left == 0:
            self.byte_value = self.next_byte()
            self.bits_left = 8
        self.bits_left -= 1
        return (self.byte_value >> self.bits_left) & 1


def decompress_enigma(rom, source):
    reader = BitReader(rom, source)
    out = bytearray()
    while True:
        if reader.bit():
            out.append(reader.next_byte())
            if len(out) > ENIGMA_MAX_OUTPUT:
                raise AssetError("output exceeds %d bytes" % ENIGMA_MAX_OUTPUT)
            continue
        if reader.bit():
            low = reader.next_byte()
            high = reader.next_byte()
            word = (high << 8) | low
            if word == 0:
                return bytes(out), reader.position - source
            distance = 0x2000 - (word >> 3)
            code = word & 7
            length = code + 2 if code else reader.next_byte() + 1
        else:
            code = 0
            for _ in range(2):
                code = (code << 1) | reader.bit()
            distance = 0x100 - reader.next_byte()
            length = code + 2
        if distance > len(out):
            raise AssetError(
                "back-reference %d bytes back at output offset %d"
                % (distance, len(out))
            )
        start = len(out) - distance
        for index in range(length):
            out.append(out[start + index])
        if len(out) > ENIGMA_MAX_OUTPUT:
            raise AssetError("output exceeds %d bytes" % ENIGMA_MAX_OUTPUT)


def decompress_span(rom, source, destination=0xFFFFFA00):
    position = source
    out = bytearray(WORK_RAM_SIZE)
    extent = 0
    base = destination & 0xFFFFFF

    def read():
        nonlocal position
        if position >= len(rom):
            raise AssetError("stream runs past the end of the ROM")
        value = rom[position]
        position += 1
        return value

    def put(offset, tile):
        nonlocal extent
        signed_offset = offset - 0x10000 if offset & 0x8000 else offset
        address = (base + signed_offset) & 0xFFFFFF
        for delta, value in ((0, (tile >> 8) & 0xFF), (1, tile & 0xFF)):
            target = (address + delta) & 0xFFFFFF
            if target >= 0xE00000:
                out[target & 0xFFFF] = value
        if offset + 2 > extent:
            extent = min(offset + 2, WORK_RAM_SIZE)

    first = read()
    if first == 0xFF:
        return bytes(out), position - source, extent
    tile = first
    while True:
        command = read()
        if command >= 0x80:
            if command == 0xFF:
                return bytes(out), position - source, extent
            tile = command
            continue
        tile = (tile & 0x0F) | (command & 0x70) | ((command & 0x0F) << 8)
        nibble = command & 0x0F
        if nibble <= 8:
            shift = 8 - nibble
            if shift == 0:
                put((read() * 2) & 0xFFFF, tile)
            else:
                value = (read() << shift) & 0xFFFF
                offset = (value + value) & 0xFFFF
                for index in range(1 << shift):
                    put((offset + 2 * index) & 0xFFFF, tile)
        else:
            read()
            for offset in range(0, WORK_RAM_SIZE, 2):
                put(offset, tile)


FORMATS = {
    "enigma": decompress_enigma,
    "span": decompress_span,
}


def decode(rom, format_name, source):
    try:
        decoder = FORMATS[format_name]
    except KeyError:
        raise AssetError("unknown format '%s'" % format_name)
    result = decoder(rom, source)
    if format_name == "span":
        data, consumed, extent = result
        return {"data": data, "compressed": consumed, "unpacked": extent}
    data, consumed = result
    return {"data": data, "compressed": consumed, "unpacked": len(data)}


def parse_offset(text):
    try:
        return int(text, 0)
    except ValueError:
        raise AssetError("invalid offset '%s'" % text)


def main(argv):
    parser = argparse.ArgumentParser(
        description="decode Ristar asset blobs from the ROM image"
    )
    parser.add_argument("--rom", required=True)
    parser.add_argument("--format", required=True, choices=sorted(FORMATS))
    parser.add_argument("--offset", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
        source = parse_offset(args.offset)
        if source < 0 or source >= len(rom):
            raise AssetError("offset %s is outside the ROM" % args.offset)
        result = decode(rom, args.format, source)
        directory = os.path.dirname(args.out)
        if directory:
            os.makedirs(directory, exist_ok=True)
        with open(args.out, "wb") as handle:
            handle.write(result["data"])
        print(
            "format=%s offset=%06X compressed=%d unpacked=%d out=%s"
            % (
                args.format,
                source,
                result["compressed"],
                result["unpacked"],
                args.out,
            )
        )
        return 0
    except (OSError, AssetError) as error:
        print("decompress: error: %s" % error, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
