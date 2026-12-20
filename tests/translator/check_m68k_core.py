#!/usr/bin/env python3
"""Byte-for-byte parity of translator/m68k-core with tools/m68k (image, decode, cycles).

Usage: ./dev -- python3 tests/translator/check_m68k_core.py [--no-rom]
"""

import argparse
import struct
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

from m68k.cycles import base_cost, opcode_table  # noqa: E402
from m68k.decode import decode, format_insn  # noqa: E402
from m68k.image import Image, mask  # noqa: E402

NAME = "check-m68k-core"
TRANSLATOR = ROOT / "translator"
DUMP = ROOT / "build" / "cargo" / "release" / "m68k-core-dump"
ROM = ROOT / "rom" / "ristar.md"
RAM_CODE_BASE = 0xFF9000
RAM_CODE = ROOT / "build" / "gen" / "ramcode_ff9000.bin"

SEED = 0x68000
RANDOM_PER_WORD = 8
ADDRESSES = (0x000000, 0x001000, 0x7FFFFF, 0xFF9000, 0xFFFFF7, 0xFFFFFA)
FIXED = (
    (0x0000, 0x0000, 0x0000, 0x0000),
    (0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF),
    (0x8000, 0x7FFF, 0x0080, 0xFF7F),
    (0x1234, 0x5678, 0x9ABC, 0xDEF0),
    (0x0100, 0xF800, 0x7F01, 0x8001),
)
EDGES = (-4, -2, -1, 0xFFFFFE, 0xFFFFFF, 0x1000000, 0x1000001)
FIELDS = (
    "addr", "length", "op", "size", "src", "dst", "cond", "target", "flow",
    "extra", "words", "format_insn", "base_cost",
)
MAX_REPORTED = 10


def ea_fields(operand):
    if operand is None:
        return "None"
    return (
        f"{operand.mode},{operand.reg},{operand.disp},{operand.xreg},"
        f"{operand.xareg},{operand.xlong},{operand.value}"
    )


def dump_line(insn):
    try:
        cost = str(base_cost(insn))
    except Exception as error:
        cost = f"E:{type(error).__name__}:{error}"
    return (
        f"{insn.addr}|{insn.length}|{insn.op}|{insn.size}|{ea_fields(insn.src)}|"
        f"{ea_fields(insn.dst)}|{insn.cond}|{insn.target}|{insn.flow}|{insn.extra!r}|"
        f"{','.join(map(str, insn.words))}|{format_insn(insn)}|{cost}"
    )


def sweep_cases():
    state = SEED
    flat = bytearray(0x1000000)
    for word in range(0x10000):
        patterns = list(FIXED)
        for _ in range(RANDOM_PER_WORD):
            group = []
            for _ in range(4):
                state = (state * 1103515245 + 12345) & 0xFFFFFFFF
                group.append(state >> 16)
            patterns.append(group)
        cases = [
            (ADDRESSES[(word + index) % len(ADDRESSES)], pattern)
            for index, pattern in enumerate(patterns)
        ]
        cases.extend((address, FIXED[0]) for address in ADDRESSES)
        for address, pattern in cases:
            data = struct.pack(">5H", word, *pattern)[:0x1000000 - address]
            flat[address:address + len(data)] = data
            yield f"addr={address:06X} opcode={word:04X}", dump_line(decode(flat, address))
    for address in EDGES:
        yield f"addr={address}", dump_line(decode(flat, address))


def sweep_command():
    def join(values):
        return ",".join(str(value) for value in values)

    return [
        str(DUMP), "sweep", str(SEED), str(RANDOM_PER_WORD), join(ADDRESSES),
        ";".join(join(pattern) for pattern in FIXED), join(EDGES),
    ]


def rom_cases(rom_data, ram_code):
    image = Image()
    image.add_segment(0, rom_data, "rom")
    image.add_segment(RAM_CODE_BASE, ram_code, "ram_code")
    for base, length in ((0, len(rom_data)), (RAM_CODE_BASE, len(ram_code))):
        for addr in range(base, base + length, 2):
            yield f"addr={addr:06X}", dump_line(decode(image.flat, addr))


def image_script():
    commands = [
        "add 0x0 4096 3 rom",
        "add 0x1FF9000 64 5 ram_code",
        "add 0x800 16 1 it's",
        "add 0xFFFFF0 32 9 tail",
        "add 0xFFFFF0 16 9 say \"hi\" it's",
        "add 0x2000 0 0 empty",
        "add 0x10000 8 4 back\\slash",
        "add 0xFF9030 4 2 ram_overlap",
        "rom_size",
    ]
    addresses = (
        -1, 0, 1, 0xFFF, 0x1000, 0x1FFF, 0x2000, 0x10006, 0x10007, 0xFF9000,
        0xFF903E, 0xFF903F, 0xFF9040, 0xFFFF9000, 0x1FF9000, 0xFFFFF0,
        0xFFFFFE, 0xFFFFFF, 0x1000000,
    )
    for addr in addresses:
        commands.extend([
            f"segment_of {addr}",
            f"contains {addr}",
            f"contains_range {addr} 2",
            f"contains_range {addr} 4",
            f"contains_range {addr} -1",
            f"read {addr} 1",
            f"read_word {addr}",
            f"read_long {addr}",
            f"mask {addr}",
            f"decode {addr}",
        ])
        if 0 <= addr < 0x1000000:
            commands.append(f"flat {addr}")
    return commands


def python_image_command(image, line):
    fields = line.split(" ")
    command = fields[0]
    numbers = [int(field, 0) for field in fields[1:4]] if command != "add" else []
    if command == "add":
        base, length, seed = (int(field, 0) for field in fields[1:4])
        name = line.split(" ", 4)[4]
        data = bytes((seed + 7 * index) & 0xFF for index in range(length))
        try:
            return repr(image.add_segment(base, data, name))
        except ValueError as error:
            return f"ValueError: {error}"
    if command == "segment_of":
        segment = image.segment_of(numbers[0])
        if segment is None:
            return "None"
        index = next(i for i, item in enumerate(image.segments) if item is segment)
        return f"{index}:{segment!r}"
    if command == "contains":
        return str(image.contains(numbers[0]))
    if command == "contains_range":
        return str(image.contains_range(numbers[0], numbers[1]))
    if command == "read":
        return str(image.read(numbers[0], numbers[1]))
    if command == "read_word":
        return str(image.read_word(numbers[0]))
    if command == "read_long":
        return str(image.read_long(numbers[0]))
    if command == "rom_size":
        return str(image.rom_size())
    if command == "mask":
        return str(mask(numbers[0]))
    if command == "flat":
        return str(image.flat[numbers[0]])
    if command == "decode":
        return dump_line(decode(image.flat, numbers[0]))
    raise ValueError(f"unknown image command {command!r}")


def first_difference(expected, actual):
    expected_fields = expected.split("|")
    actual_fields = actual.split("|")
    if len(expected_fields) != len(FIELDS) or len(actual_fields) != len(FIELDS):
        return "field-count"
    for name, left, right in zip(FIELDS, expected_fields, actual_fields):
        if left != right:
            return name
    return "line"


class Tally:
    def __init__(self):
        self.compared = 0
        self.mismatches = 0
        self.problems = []

    def mismatch(self, sweep, label, field):
        self.mismatches += 1
        if self.mismatches <= MAX_REPORTED:
            print(f"mismatch sweep={sweep} {label} field={field}")


def compare_stream(tally, sweep, cases, command):
    process = subprocess.Popen(
        command, stdout=subprocess.PIPE, text=True, bufsize=1 << 20,
    )
    count = 0
    for label, expected in cases:
        actual = process.stdout.readline()
        if not actual:
            tally.problems.append(f"{sweep}: Rust output ended after {count} lines")
            break
        actual = actual.rstrip("\n")
        count += 1
        if actual != expected:
            tally.mismatch(sweep, label, first_difference(expected, actual))
    else:
        if process.stdout.read():
            tally.problems.append(f"{sweep}: Rust printed more than {count} lines")
    process.stdout.close()
    if process.wait() != 0:
        tally.problems.append(f"{sweep}: m68k-core-dump exited {process.returncode}")
    tally.compared += count
    print(f"{sweep}: compared={count}")


def compare_image(tally):
    commands = image_script()
    result = subprocess.run(
        [str(DUMP), "image"], input="\n".join(commands) + "\n",
        capture_output=True, text=True, check=False,
    )
    if result.returncode != 0:
        tally.problems.append(f"image: m68k-core-dump exited {result.returncode}")
        return
    actual_lines = result.stdout.splitlines()
    if len(actual_lines) != len(commands):
        tally.problems.append(
            f"image: {len(actual_lines)} results for {len(commands)} commands"
        )
    image = Image()
    for index, (command, actual) in enumerate(zip(commands, actual_lines)):
        expected = python_image_command(image, command)
        if expected != actual:
            tally.mismatch("image", f"command={index} {command.split(' ')[0]}", "result")
    print(f"image: commands={len(commands)}")


def compare_opcode_table(tally):
    actual = subprocess.run(
        [str(DUMP), "opcode-table"], capture_output=True, check=False,
    )
    expected = opcode_table()
    if actual.returncode != 0 or len(actual.stdout) != len(expected):
        tally.problems.append(
            f"opcode_table: exit {actual.returncode}, {len(actual.stdout)} bytes"
        )
        return
    differing = [word for word in range(len(expected)) if expected[word] != actual.stdout[word]]
    for word in differing[:MAX_REPORTED]:
        print(f"mismatch opcode_table opcode={word:04X}")
    tally.mismatches += len(differing)
    print(f"opcode_table: entries={len(expected)} mismatches={len(differing)}")


def build_dump():
    result = subprocess.run(
        ["cargo", "build", "--release", "--quiet", "-p", "m68k-core", "--bin", "m68k-core-dump"],
        cwd=TRANSLATOR, check=False,
    )
    return result.returncode == 0 and DUMP.exists()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--no-rom", action="store_true", help="run only the ROM-free sweep")
    arguments = parser.parse_args()
    started = time.monotonic()
    if not build_dump():
        print(f"FAIL: {NAME} cargo build of m68k-core-dump failed")
        return 1
    rom_data = ram_code = None
    if not arguments.no_rom:
        for path in (ROM, RAM_CODE):
            if not path.exists():
                print(f"FAIL: {NAME} missing {path.relative_to(ROOT)} (use --no-rom without it)")
                return 1
        rom_data = ROM.read_bytes()
        ram_code = RAM_CODE.read_bytes()
    tally = Tally()
    compare_opcode_table(tally)
    compare_image(tally)
    compare_stream(tally, "opcodes", sweep_cases(), sweep_command())
    if rom_data is not None:
        compare_stream(
            tally, "rom", rom_cases(rom_data, ram_code),
            [str(DUMP), "rom", str(ROM), f"{RAM_CODE_BASE:X}:{RAM_CODE}"],
        )
    print(f"time={time.monotonic() - started:.1f}s")
    for problem in tally.problems:
        print(problem)
    if tally.problems:
        print(f"FAIL: {NAME} {tally.problems[0]}")
        return 1
    if tally.mismatches:
        print(f"FAIL: {NAME} mismatches={tally.mismatches} compared={tally.compared}")
        return 1
    print(f"PASS: {NAME} compared={tally.compared}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
