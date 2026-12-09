#!/usr/bin/env python3
"""Decompressor for the code blocks the game expands into work RAM.

The compressed stream is a bit stream read most significant bit first; each byte
supplies eight bits and a new byte is fetched when it runs out.  Tokens:

  1        literal: the next byte is copied to the output.
  0 1      back-reference: the next two bytes b1,b2 form the word b1 | b2<<8.
           A zero word ends the block.  The word's bits 3..15 give the distance
           behind the output pointer as 8192 - (word >> 3), so 1..8192 bytes.
           The low three bits are a length code: nonzero means code + 2 bytes,
           zero means one more byte follows and the length is byte + 1, so the
           two forms cover 3..9 and 1..256 bytes.
  0 0      short back-reference: two more bits (most significant first) are the
           length code and the next byte is the distance subtracted from 256.
           Length is code + 2 (2..5 bytes), distance 1..256.

Bytes are always read straight from the stream, so a token's operand bytes are
consumed outside the bit reservoir.  Copies run byte by byte and may overlap
the output, which is how a run repeats bytes it is still producing.  The zero
word that terminates the block is part of the consumed input.
"""

import argparse
import os
import re
import sys

NAME_RE = re.compile(r"^[a-z0-9_]+$")
WORK_RAM_SIZE = 0x10000


class RamCodeError(Exception):
    pass


class Block:
    def __init__(self, source, dest, size, name):
        self.source = source
        self.dest = dest
        self.size = size
        self.name = name


class BitReader:
    def __init__(self, rom, position):
        self.rom = rom
        self.position = position
        self.byte_value = 0
        self.bits_left = 0

    def next_byte(self):
        if self.position >= len(self.rom):
            raise RamCodeError("compressed stream runs past the end of the ROM")
        value = self.rom[self.position]
        self.position += 1
        return value

    def bit(self):
        if self.bits_left == 0:
            self.byte_value = self.next_byte()
            self.bits_left = 8
        self.bits_left -= 1
        return (self.byte_value >> self.bits_left) & 1


def read_blocks(path):
    blocks = []
    with open(path, "r", encoding="utf-8") as handle:
        for number, line in enumerate(handle, 1):
            line = line.split("#", 1)[0].strip()
            if not line:
                continue
            fields = line.split()
            if len(fields) != 4:
                raise RamCodeError("%s:%d: expected 4 fields, got %d" % (path, number, len(fields)))
            try:
                source = int(fields[0], 16)
                dest = int(fields[1], 16)
                size = int(fields[2], 10)
            except ValueError:
                raise RamCodeError("%s:%d: addresses must be hex and size decimal" % (path, number))
            name = fields[3]
            if not NAME_RE.match(name):
                raise RamCodeError("%s:%d: invalid block name '%s'" % (path, number, name))
            if size <= 0:
                raise RamCodeError("%s:%d: size must be positive" % (path, number))
            blocks.append(Block(source, dest, size, name))
    if not blocks:
        raise RamCodeError("%s: no blocks" % path)
    return blocks


def decompress(rom, source):
    reader = BitReader(rom, source)
    out = bytearray()
    while True:
        if reader.bit():
            out.append(reader.next_byte())
            continue
        if reader.bit():
            low = reader.next_byte()
            high = reader.next_byte()
            word = (high << 8) | low
            if word == 0:
                return bytes(out), reader.position - source
            distance = 8192 - (word >> 3)
            code = word & 7
            length = code + 2 if code else reader.next_byte() + 1
        else:
            code = 0
            for _ in range(2):
                code = (code << 1) | reader.bit()
            distance = 256 - reader.next_byte()
            length = code + 2
        if distance > len(out):
            raise RamCodeError("back-reference %d bytes back at output offset %d" % (distance, len(out)))
        start = len(out) - distance
        for index in range(length):
            out.append(out[start + index])


def block_named(blocks, name):
    for block in blocks:
        if block.name == name:
            return block
    raise RamCodeError("no block named '%s' in the list" % name)


def extract(rom, blocks, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    for block in blocks:
        data, consumed = decompress(rom, block.source)
        if len(data) != block.size:
            raise RamCodeError(
                "%s: ROM %06X decompressed to %d bytes, the list says %d"
                % (block.name, block.source, len(data), block.size))
        path = os.path.join(out_dir, "ramcode_%s.bin" % block.name)
        with open(path, "wb") as handle:
            handle.write(data)
        print("ramcode %s: size=%d compressed=%d -> %s" % (block.name, len(data), consumed, path))


def check(rom, blocks, name, reference_path):
    block = block_named(blocks, name)
    data, _ = decompress(rom, block.source)
    if len(data) != block.size:
        raise RamCodeError(
            "%s: ROM %06X decompressed to %d bytes, the list says %d"
            % (block.name, block.source, len(data), block.size))
    with open(reference_path, "rb") as handle:
        reference = handle.read()
    if len(reference) == WORK_RAM_SIZE:
        offset = block.dest & 0xFFFF
        reference = reference[offset:offset + len(data)]
    equal = reference == data
    print("ramcode %s: size=%d equal=%s" % (block.name, len(data), "yes" if equal else "no"))
    return 0 if equal else 1


def main(argv):
    parser = argparse.ArgumentParser(description="extract the code blocks the game decompresses to RAM")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--list", required=True)
    parser.add_argument("--out-dir")
    parser.add_argument("--check-against")
    parser.add_argument("--name")
    args = parser.parse_args(argv)

    if args.check_against and not args.name:
        parser.error("--check-against needs --name")
    if args.name and not args.check_against:
        parser.error("--name needs --check-against")
    if args.out_dir and args.check_against:
        parser.error("--out-dir and --check-against are exclusive")

    try:
        with open(args.rom, "rb") as handle:
            rom = handle.read()
        blocks = read_blocks(args.list)
        if args.check_against:
            return check(rom, blocks, args.name, args.check_against)
        if args.out_dir:
            extract(rom, blocks, args.out_dir)
            return 0
        parser.error("one of --out-dir or --check-against is required")
    except (OSError, RamCodeError) as error:
        print("ramcode: error: %s" % error, file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
