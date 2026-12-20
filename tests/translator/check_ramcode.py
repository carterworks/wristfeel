#!/usr/bin/env python3
"""check-ramcode parity: translator/ramcode (ristar-ramcode) against tools/ramcode.py.

    ./dev -- python3 tests/translator/check_ramcode.py [--no-rom]

Both tools run on the same inputs, each into a fresh directory under
build/work/translator-parity/ramcode/<case>/{python,rust}, compared as in
check_z80.py (exit code, stdout, stderr, file names, bytes).  --no-rom uses
streams compressed here from generated data, so CI can run it without a ROM.

Only counts, case names, file names and offsets are printed (AGENTS rule 15).
"""

import argparse
import os
import random
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from check_z80 import Cases, Mismatch, ROM, ROOT, build, rel, write  # noqa: E402

PY_TOOL = os.path.join(ROOT, "tools", "ramcode.py")
LIST = os.path.join(ROOT, "db", "ramcode.txt")
WORK_RAM_SIZE = 0x10000


class BitWriter:
    """The encoder side of the stream: a flags byte is placed where the reader
    will be when it runs out of bits, between operand bytes."""

    def __init__(self):
        self.stream = bytearray()
        self.flags_at = 0
        self.bits_left = 0

    def bit(self, value):
        if self.bits_left == 0:
            self.flags_at = len(self.stream)
            self.stream.append(0)
            self.bits_left = 8
        self.bits_left -= 1
        if value:
            self.stream[self.flags_at] |= 1 << self.bits_left

    def byte(self, value):
        self.stream.append(value)


def longest_match(data, position, chains):
    best_length, best_distance = 0, 0
    for start in reversed(chains.get(data[position:position + 2], [])[-24:]):
        distance = position - start
        if distance > 8191:
            continue
        length = 0
        while (length < 256 and position + length < len(data)
               and data[start + length] == data[position + length]):
            length += 1
        if length > best_length:
            best_length, best_distance = length, distance
    return best_length, best_distance


def compress(data, rng):
    """Every token form of tools/ramcode.py's format, chosen at random where
    more than one fits, so the stream exercises all of them."""
    writer = BitWriter()
    chains = {}
    position = 0
    while position < len(data):
        length, distance = longest_match(data, position, chains)
        choice = rng.random()
        if length >= 2 and distance <= 256 and choice < 0.4:
            length = min(length, 5)
            writer.bit(0)
            writer.bit(0)
            writer.bit((length - 2) >> 1)
            writer.bit((length - 2) & 1)
            writer.byte(256 - distance)
        elif length >= 3 and choice < 0.7:
            length = min(length, 9)
            word = ((8192 - distance) << 3) | (length - 2)
            writer.bit(0)
            writer.bit(1)
            writer.byte(word & 0xFF)
            writer.byte(word >> 8)
        elif length >= 1 and choice < 0.9:
            length = rng.randint(1, length) if rng.random() < 0.2 else length
            word = (8192 - distance) << 3
            writer.bit(0)
            writer.bit(1)
            writer.byte(word & 0xFF)
            writer.byte(word >> 8)
            writer.byte(length - 1)
        else:
            length = 1
            writer.bit(1)
            writer.byte(data[position])
        for index in range(position, position + length):
            chains.setdefault(data[index:index + 2], []).append(index)
        position += length
    writer.bit(0)
    writer.bit(1)
    writer.byte(0)
    writer.byte(0)
    return bytes(writer.stream)


def sample_data(rng, size):
    data = bytearray()
    while len(data) < size:
        kind = rng.randrange(4)
        if kind == 0:
            data += bytes(rng.randrange(256) for _ in range(rng.randint(1, 40)))
        elif kind == 1:
            data += bytes([rng.randrange(256)]) * rng.randint(2, 300)
        elif kind == 2 and data:
            start = rng.randrange(len(data))
            data += data[start:start + rng.randint(2, 200)]
        else:
            data += bytes(rng.choice(b"\x4E\x75\x30\x3C\x00\x01") for _ in range(rng.randint(1, 30)))
    return bytes(data[:size])


class Synthetic:
    def __init__(self, directory, rng):
        self.blocks = []
        rom = bytearray(bytes((i * 13 + 5) & 0xFF for i in range(0x300)))
        for index, size in enumerate([1, 2, 37, 600, 2218, 5000, 9000]):
            data = sample_data(rng, size)
            source = len(rom)
            rom += compress(data, rng)
            rom += bytes(rng.randrange(256) for _ in range(rng.randrange(8)))
            dest = rng.choice([0xFF9000, 0xFF0000, 0xFFF000, 0x00A000, 0xFFFF80])
            self.blocks.append(("blk_%d" % index, source, dest, data))
        self.rom = os.path.join(directory, "rom.bin")
        write(self.rom, bytes(rom))
        self.rom_size = len(rom)
        self.directory = directory

    def list_text(self, blocks=None):
        blocks = self.blocks if blocks is None else blocks
        return "".join("%06X %06X %d %s\n" % (source, dest, len(data), name)
                       for name, source, dest, data in blocks)


def synthetic_cases(cases, rng):
    directory = os.path.join(cases.area, "synthetic-input")
    synthetic = Synthetic(directory, rng)
    good_list = os.path.join(directory, "good.txt")
    write(good_list, "# synthetic blocks\n" + synthetic.list_text())
    argv0 = [sys.executable, PY_TOOL]

    def extract(rom, list_path):
        return lambda out_dir: ["--rom", rel(rom), "--list", rel(list_path),
                                "--out-dir", rel(os.path.join(out_dir, "gen"))]

    def check(rom, list_path, name, reference):
        return lambda _out: ["--rom", rel(rom), "--list", rel(list_path), "--name", name,
                             "--check-against", rel(reference)]

    cases.both("synthetic-extract", extract(synthetic.rom, good_list), argv0)

    for name, _, dest, data in synthetic.blocks:
        references = {"whole": data, "flipped": data[:-1] + bytes([data[-1] ^ 1]),
                      "longer": data + b"\x00", "empty": b""}
        ram = bytearray(WORK_RAM_SIZE)
        offset = dest & 0xFFFF
        ram[offset:offset + len(data)] = data[:WORK_RAM_SIZE - offset]
        references["ram"] = bytes(ram)
        references["ram-shifted"] = bytes(ram[1:] + ram[:1])
        for kind, reference in references.items():
            path = os.path.join(directory, "reference-%s-%s.bin" % (name, kind))
            write(path, reference)
            cases.both("synthetic-check-%s-%s" % (name, kind),
                       check(synthetic.rom, good_list, name, path), argv0)
    cases.both("synthetic-check-unknown-name",
               check(synthetic.rom, good_list, "nothing", synthetic.rom), argv0)
    cases.both("synthetic-check-missing-reference",
               check(synthetic.rom, good_list, "blk_0", os.path.join(directory, "absent.bin")),
               argv0)

    first_name, first_source, first_dest, first_data = synthetic.blocks[2]
    lists = {
        "wrong-size-late": synthetic.list_text() + "%06X FF9000 %d late\n"
        % (first_source, len(first_data) + 1),
        "source-past-end": "%X FF9000 10 past\n" % (synthetic.rom_size + 5),
        "source-at-end": "%X FF9000 10 edge\n" % synthetic.rom_size,
        "source-negative-in-range": "-%X FF9000 10 neg\n" % 0x40,
        "source-negative-out-of-range": "-%X FF9000 10 neg\n" % (synthetic.rom_size + 3),
        "three-fields": "0300 FF9000 10\n",
        "five-fields": "0300 FF9000 10 a b\n",
        "bad-hex": "03G0 FF9000 10 a\n",
        "bad-decimal": "0300 FF9000 1A a\n",
        "size-zero": "0300 FF9000 0 a\n",
        "size-negative": "0300 FF9000 -5 a\n",
        "name-upper": "0300 FF9000 5 Bad\n",
        "name-dash": "0300 FF9000 5 a-b\n",
        "empty": "",
        "comments-only": "# nothing\n   # here\n\n",
        "crlf-cr-tabs-inline-comments": "# c\r\n%06X\t%06X  %d %s # trailing\r\r%06X %06X %d %s\n"
        % (first_source, first_dest, len(first_data), first_name,
           synthetic.blocks[3][1], synthetic.blocks[3][2], len(synthetic.blocks[3][3]),
           synthetic.blocks[3][0]),
        "prefixes-underscores-unicode-space": "0x%06X 0xFF_9000 +%d %s\n"
        % (first_source, len(first_data), first_name),
        "vertical-tab-in-line": "0300\x0bFF9000 10 a\n",
        "not-utf8": b"# \xc3\x28\n0300 FF9000 10 a\n",
    }
    for name, text in lists.items():
        path = os.path.join(directory, "list-%s.txt" % name)
        write(path, text)
        cases.both("synthetic-list-%s" % name, extract(synthetic.rom, path), argv0)

    for seed in range(40):
        stream_rng = random.Random(seed)
        rom = bytes(stream_rng.randrange(256) for _ in range(stream_rng.choice([16, 300, 4000])))
        path = os.path.join(directory, "random-%02d.bin" % seed)
        write(path, rom)
        list_path = os.path.join(directory, "random-%02d.txt" % seed)
        write(list_path, "%X FF9000 %d r%02d\n" % (stream_rng.randrange(len(rom)),
                                                  stream_rng.randint(1, 3000), seed))
        cases.both("synthetic-random-stream-%02d" % seed, extract(path, list_path), argv0)

    def out_dir_is_file(out_dir):
        blocker = os.path.join(out_dir, "blocker")
        write(blocker, "file")
        return ["--rom", rel(synthetic.rom), "--list", rel(good_list), "--out-dir", rel(blocker)]
    cases.both("synthetic-out-dir-is-a-file", out_dir_is_file, argv0)
    cases.both("synthetic-list-is-a-directory", extract(synthetic.rom, directory), argv0)
    cases.both("synthetic-rom-missing",
               extract(os.path.join(directory, "absent.md"), good_list), argv0)
    cases.both("synthetic-list-missing",
               extract(synthetic.rom, os.path.join(directory, "absent.txt")), argv0)
    return synthetic, good_list


def cli_cases(cases, synthetic, good_list):
    rom, listing = rel(synthetic.rom), rel(good_list)
    argument_sets = [
        [], ["--rom", rom], ["--list", listing], ["--rom", rom, "--list", listing],
        ["--rom", rom, "--list", listing, "--name", "blk_0"],
        ["--rom", rom, "--list", listing, "--check-against", rom],
        ["--rom", rom, "--list", listing, "--out-dir", "x", "--check-against", rom,
         "--name", "blk_0"],
        ["-h"], ["--help"], ["--foo"], ["--rom", rom, "--list", listing, "extra"],
        ["--r", rom, "--l", listing, "--c", rom, "--n", "blk_1"],
        ["--rom=" + rom, "--list=" + listing, "--check-against=", "--name", "blk_1"],
        ["--rom", rom, "--list", listing, "--out-dir="],
        ["--rom", rom, "--list", listing, "--name="],
        ["--rom", "--list", listing], ["--rom", rom, "--list"],
        ["--rom", rom, "--list", listing, "--", "x"],
        ["--rom", os.path.join(rel(synthetic.directory), "absent"), "--list", listing,
         "--out-dir", rel(os.path.join(cases.area, "never-created"))],
    ]
    for index, arguments in enumerate(argument_sets):
        cases.both("cli-%02d" % index, lambda _out, arguments=arguments: list(arguments),
                   [sys.executable, PY_TOOL])


def real_rom_cases(cases):
    argv0 = [sys.executable, PY_TOOL]

    def extract(list_path):
        return lambda out_dir: ["--rom", rel(ROM), "--list", rel(list_path),
                                "--out-dir", rel(os.path.join(out_dir, "gen"))]

    cases.both("rom-extract", extract(LIST), argv0)
    extracted = os.path.join(cases.area, "rom-extract", "python", "gen", "ramcode_ff9000.bin")
    if not os.path.exists(extracted):
        cases.failures.append("rom-extract: the Python tool wrote no ramcode_ff9000.bin")
        return
    with open(extracted, "rb") as handle:
        data = handle.read()
    inputs = os.path.join(cases.area, "rom-input")
    ram = bytearray(WORK_RAM_SIZE)
    ram[0x9000:0x9000 + len(data)] = data
    references = {"whole": data, "ram": bytes(ram), "flipped": data[:-1] + bytes([data[-1] ^ 0x80]),
                  "ram-zero": bytes(WORK_RAM_SIZE), "short": data[:-1]}
    for kind, reference in references.items():
        path = os.path.join(inputs, "reference-%s.bin" % kind)
        write(path, reference)
        cases.both("rom-check-%s" % kind,
                   lambda _out, path=path: ["--rom", rel(ROM), "--list", rel(LIST), "--name",
                                            "ff9000", "--check-against", rel(path)], argv0)
    with open(LIST, encoding="utf-8") as handle:
        fields = [line.split() for line in handle if line.strip() and not line.startswith("#")][0]
    lists = {
        "wrong-size": "%s %s %d %s\n" % (fields[0], fields[1], int(fields[2]) + 1, fields[3]),
        "two-names": "%s\n%s %s %s copy\n" % (" ".join(fields), fields[0], fields[1], fields[2]),
        "source-elsewhere": "000200 FF9000 100 elsewhere\n",
        "source-past-end": "FFFFFFF FF9000 100 past\n",
        "source-negative": "-100 FF9000 100 negative\n",
    }
    for name, text in lists.items():
        path = os.path.join(inputs, "list-%s.txt" % name)
        write(path, text)
        cases.both("rom-list-%s" % name, extract(path), argv0)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--no-rom", action="store_true",
                        help="skip the cases that read rom/ristar.md")
    args = parser.parse_args()
    start = time.time()
    try:
        binary = build("ramcode", "ristar-ramcode")
    except Mismatch as error:
        print("FAIL: check-ramcode %s" % error)
        return 1
    cases = Cases(binary, "ramcode")
    if not args.no_rom:
        if not os.path.exists(ROM):
            print("FAIL: check-ramcode %s is missing (use --no-rom to skip the ROM cases)"
                  % rel(ROM))
            return 1
        before = cases.runs
        real_rom_cases(cases)
        print("rom: %d cases" % (cases.runs - before))
    before = cases.runs
    synthetic, good_list = synthetic_cases(cases, random.Random(0x8A96))
    print("synthetic: %d cases, %d blocks of %d bytes"
          % (cases.runs - before, len(synthetic.blocks),
             sum(len(data) for _, _, _, data in synthetic.blocks)))
    before = cases.runs
    cli_cases(cases, synthetic, good_list)
    print("cli: %d cases" % (cases.runs - before))
    for failure in cases.failures[:20]:
        print("mismatch %s" % failure)
    summary = "files=%d runs=%d rom=%s seconds=%.0f" % (
        cases.files, cases.runs, "no" if args.no_rom else "yes", time.time() - start)
    if cases.failures:
        print("FAIL: check-ramcode %d mismatches %s" % (len(cases.failures), summary))
        return 1
    print("PASS: check-ramcode %s" % summary)
    return 0


if __name__ == "__main__":
    sys.exit(main())
