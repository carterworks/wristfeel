#!/usr/bin/env python3
"""Byte-for-byte parity of translator/m68k-emit with tools/m68k/emit.py and families/.

Usage: ./dev -- python3 tests/translator/check_m68k_emit.py [--no-rom]
"""

import argparse
import random
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

from m68k.decode import EA, Insn, decode  # noqa: E402
from m68k.emit import TestFlow, emit_insn, is_supported_op, supported  # noqa: E402
from m68k.families import FAMILY_NAMES, FAMILY_OF, load_families  # noqa: E402
from m68k.image import Image  # noqa: E402

NAME = "check-m68k-emit"
TRANSLATOR = ROOT / "translator"
DUMP = ROOT / "build" / "cargo" / "release" / "m68k-emit-dump"
ROM = ROOT / "rom" / "ristar.md"
RAM_CODE_BASE = 0xFF9000
RAM_CODE = ROOT / "build" / "gen" / "ramcode_ff9000.bin"

SEED = 0x68000
CASE_BASE = 0x1000
ADDRESSES = (0x001000, 0xFF9000, 0x7FFFF0, 0xFFFFF4)
PATTERNS = (
    (0x0000, 0x0000, 0x0000, 0x0000),
    (0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF),
    (0x8000, 0x7FFF, 0x0080, 0xFF7F),
    (0x1234, 0x5678, 0x9ABC, 0xDEF0),
    (0x0100, 0xF800, 0x7F01, 0x8001),
)
SEPARATOR = "\x1f"
MAX_REPORTED = 10


class HookFlow(TestFlow):
    """TestFlow with every hook overridden; mirrored by HookFlow in m68k-emit-dump.

    TestFlow keeps Flow's defaults, which emit nothing for after_sr_write and
    refresh_skip, so without this flow a hook called in the wrong place, with
    an int where Python passes a C expression, or not at all, would not show.
    """

    def add_extra_cycles(self, ctx, amount):
        ctx.emit(f"EXTRA[{_kind(amount)}]({amount});")

    def pc_relative(self, value):
        return (value & 0xFFFFFF) | 0xFF000000

    def after_sr_write(self, ctx, next_pc):
        if isinstance(next_pc, int):
            next_pc = f"0x{self.pc_relative(next_pc) & 0xFFFFFFFF:08X}u"
        ctx.emit(f"if (c->irq > c->imask && m68k_irq_in_insn(c, {next_pc})) return;")

    def refresh_skip(self, ctx, busy_mclk, condition=None):
        call = f"m68k_refresh_skip[{_kind(busy_mclk)}](c, {busy_mclk});"
        ctx.emit(call if condition is None else f"if ({condition}) {call}")

    def trap(self, ctx, reason):
        mark = ctx.new("trap")
        ctx.emit(f'm68k_trap(c, 0x{ctx.insn.addr:06X}u, "{reason}"); /* {mark} */')


def _kind(value):
    return "int" if isinstance(value, int) else "expr"


FLOWS = (("test", TestFlow), ("hooks", HookFlow))


def emitted(insn, flow):
    try:
        return SEPARATOR.join(emit_insn(insn, flow))
    except Exception as error:
        return f"E:{type(error).__name__}:{error}"


def insn_results(label, insn):
    for flow_name, flow_class in FLOWS:
        yield f"{label} flow={flow_name}", emitted(insn, flow_class())


def family_encodings():
    modules = load_families()
    for name in FAMILY_NAMES:
        module = modules[name]
        for data in module.cases(random.Random(SEED)):
            yield name, data


def case_results(encodings):
    for index, (family, data) in enumerate(encodings):
        buffer = bytearray(CASE_BASE + len(data) + 8)
        buffer[CASE_BASE:CASE_BASE + len(data)] = data
        insn = decode(buffer, CASE_BASE)
        yield from insn_results(f"family={family} case={index} opcode={data[0]:02X}{data[1]:02X}", insn)


def opcode_results():
    flat = bytearray(0x1000000)
    for word in range(0x10000):
        for index, pattern in enumerate(PATTERNS):
            address = ADDRESSES[(word + index) % len(ADDRESSES)]
            data = struct.pack(">5H", word, *pattern)[:0x1000000 - address]
            flat[address:address + len(data)] = data
            insn = decode(flat, address)
            yield from insn_results(f"addr={address:06X} opcode={word:04X} pattern={index}", insn)


def opcode_command():
    def join(values):
        return ",".join(str(value) for value in values)

    return [str(DUMP), "opcodes", join(ADDRESSES), ";".join(join(pattern) for pattern in PATTERNS)]


def rom_results(rom_data, ram_code):
    image = Image()
    image.add_segment(0, rom_data, "rom")
    image.add_segment(RAM_CODE_BASE, ram_code, RAM_CODE.name)
    for base, length in ((0, len(rom_data)), (RAM_CODE_BASE, len(ram_code))):
        for addr in range(base, base + length, 2):
            yield from insn_results(f"addr={addr:06X}", decode(image.flat, addr))


SYNTHETIC_MODES = (
    None, "dreg", "areg", "ind", "postinc", "predec", "disp", "index", "absw",
    "absl", "pcdisp", "pcindex", "imm",
)
MALFORMED = "E:Malformed"


def synthetic_operand(mode, register):
    if mode is None:
        return None
    return EA(mode, register, -8, 3, register % 2 == 1, register == 7, 0x12345678 >> register)


def ea_text(operand):
    if operand is None:
        return "None"
    return (
        f"{operand.mode},{operand.reg},{operand.disp},{operand.xreg},"
        f"{int(operand.xareg)},{int(operand.xlong)},{operand.value}"
    )


def synthetic_insns():
    """Operand shapes the decoder never produces, to reach the error paths.

    Python raises Unsupported for some and AttributeError, KeyError or
    TypeError for operands an emitter takes for granted; the Rust port
    reports the latter as one Malformed error, so only that kind is compared.
    """
    ops = sorted(op_name for op_name in FAMILY_OF if is_supported_op(op_name))
    for op_name in ops:
        for size_index, size in enumerate((1, 2, 4)):
            for src_mode in SYNTHETIC_MODES:
                for dst_mode in SYNTHETIC_MODES:
                    flag = (size_index + SYNTHETIC_MODES.index(dst_mode)) % 2 == 0
                    insn = Insn(
                        0x2000, 4, op_name, size,
                        synthetic_operand(src_mode, 7 if size == 1 else 2),
                        synthetic_operand(dst_mode, 7 if size == 4 else 5),
                        cond=size_index + 5, target=0xFF3000,
                        extra={
                            "to_mem": flag, "regs": [0, 9, 15][:size_index + 1],
                            "vector": 5, "disp": -8, "to_usp": flag,
                        },
                    )
                    line = "|".join((
                        op_name, str(size), ea_text(insn.src), ea_text(insn.dst),
                        str(insn.cond), str(insn.target), str(int(flag)),
                    ))
                    yield line, insn


def synthetic_results(insns):
    for index, (_, insn) in enumerate(insns):
        for label, expected in insn_results(f"synthetic={index} op={insn.op}", insn):
            if expected.startswith("E:") and not expected.startswith("E:Unsupported:"):
                expected = MALFORMED
            yield label, expected


def normalize_malformed(actual):
    return MALFORMED if actual.startswith(MALFORMED + ":") else actual


def first_difference(expected, actual):
    expected_lines = expected.split(SEPARATOR)
    actual_lines = actual.split(SEPARATOR)
    for number, (left, right) in enumerate(zip(expected_lines, actual_lines), start=1):
        if left != right:
            return f"line={number}"
    return f"lines={len(expected_lines)}/{len(actual_lines)}"


class Tally:
    def __init__(self):
        self.compared = 0
        self.mismatches = 0
        self.problems = []

    def mismatch(self, sweep, label, where):
        self.mismatches += 1
        if self.mismatches <= MAX_REPORTED:
            print(f"mismatch sweep={sweep} {label} {where}")


def compare_stream(tally, sweep, results, command, stdin_text=None, normalize=None):
    process = subprocess.Popen(
        command,
        stdin=subprocess.PIPE if stdin_text is not None else subprocess.DEVNULL,
        stdout=subprocess.PIPE, text=True, bufsize=1 << 20,
    )
    feeder = None
    if stdin_text is not None:
        def feed():
            process.stdin.write(stdin_text)
            process.stdin.close()

        feeder = threading.Thread(target=feed)
        feeder.start()
    count = 0
    for label, expected in results:
        actual = process.stdout.readline()
        if not actual:
            tally.problems.append(f"{sweep}: Rust output ended after {count} results")
            break
        actual = actual[:-1] if actual.endswith("\n") else actual
        count += 1
        if normalize is not None:
            actual = normalize(actual)
        if actual != expected:
            tally.mismatch(sweep, label, first_difference(expected, actual))
    else:
        if process.stdout.read():
            tally.problems.append(f"{sweep}: Rust printed more than {count} results")
    process.stdout.close()
    if feeder is not None:
        feeder.join()
    if process.wait() != 0:
        tally.problems.append(f"{sweep}: m68k-emit-dump exited {process.returncode}")
    tally.compared += count
    print(f"{sweep}: compared={count}")


def compare_registry(tally):
    names = sorted(set(FAMILY_OF) | {"illegal", "nop", "no_such_op", "", "MOVE"})
    expected = [",".join(FAMILY_NAMES)]
    for name in names:
        valid = name in FAMILY_OF
        has_insn = supported(Insn(0, 2, name)) if valid else None
        expected.append(
            f"{name}|{is_supported_op(name)}|{has_insn}|{FAMILY_OF.get(name)}"
        )
    result = subprocess.run(
        [str(DUMP), "registry"], input="\n".join(names) + "\n",
        capture_output=True, text=True, check=False,
    )
    actual = result.stdout.splitlines()
    if result.returncode != 0 or len(actual) != len(expected):
        tally.problems.append(f"registry: exit {result.returncode}, {len(actual)} lines")
        return
    for index, (left, right) in enumerate(zip(expected, actual)):
        if left != right:
            tally.mismatch("registry", f"entry={index}", "value")
    tally.compared += len(expected)
    print(f"registry: compared={len(expected)}")


def build_dump():
    result = subprocess.run(
        ["cargo", "build", "--release", "--quiet", "-p", "m68k-emit", "--bin", "m68k-emit-dump"],
        cwd=TRANSLATOR, check=False,
    )
    return result.returncode == 0 and DUMP.exists()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--no-rom", action="store_true", help="run only the ROM-free sweeps")
    arguments = parser.parse_args()
    started = time.monotonic()
    if not build_dump():
        print(f"FAIL: {NAME} cargo build of m68k-emit-dump failed")
        return 1
    rom_data = ram_code = None
    if not arguments.no_rom:
        for path in (ROM, RAM_CODE):
            if not path.exists():
                print(f"FAIL: {NAME} missing {path.relative_to(ROOT)} (use --no-rom without it)")
                return 1
        rom_data = ROM.read_bytes()
        ram_code = RAM_CODE.read_bytes()
    load_families()
    tally = Tally()
    compare_registry(tally)
    encodings = list(family_encodings())
    print(f"families: cases={len(encodings)}")
    compare_stream(
        tally, "families", case_results(encodings), [str(DUMP), "cases"],
        stdin_text="".join(data.hex() + "\n" for _, data in encodings),
    )
    synthetic = list(synthetic_insns())
    compare_stream(
        tally, "synthetic", synthetic_results(synthetic), [str(DUMP), "synthetic"],
        stdin_text="".join(line + "\n" for line, _ in synthetic),
        normalize=normalize_malformed,
    )
    compare_stream(tally, "opcodes", opcode_results(), opcode_command())
    if rom_data is not None:
        compare_stream(
            tally, "rom", rom_results(rom_data, ram_code),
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
