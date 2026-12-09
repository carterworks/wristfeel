#!/usr/bin/env python3
"""Translate the Z80 driver image into C, or emit one instruction for testing.

    python3 tools/z80/translate.py --rom rom/ristar.md --db db/z80 \
        --out build/z80 --gen build/gen/z80
    python3 tools/z80/translate.py --one '36 12' --at 1000 --out one.c
    python3 tools/z80/translate.py --coverage --out build/z80/coverage.c
"""

import argparse
import hashlib
import os
import sys

try:
    sys.path.insert(0, os.path.dirname(os.path.dirname(
        os.path.abspath(__file__))))
    from z80.analysis import AnalysisError, analyze
    from z80.decode import Unsupported, decode
    from z80.emit import EmitError, operand_byte_offsets
    from z80.program import one_lines, program_lines
except Exception as error:  # pragma: no cover - import failure is a build error
    print("FAIL: z80-translate (cannot import tools/z80: %s)" % error)
    sys.exit(1)


class TranslateError(Exception):
    pass


def read_image(db_dir, rom_path):
    path = os.path.join(db_dir, "image.txt")
    try:
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except FileNotFoundError:
        raise TranslateError("missing %s" % path)
    for number, line in enumerate(lines, 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 5:
            raise TranslateError("%s:%d: expected SOURCE BASE SIZE SHA1 NAME"
                                 % (path, number))
        source = int(fields[0], 16)
        base = int(fields[1], 16)
        size = int(fields[2], 16)
        expected = fields[3].lower()
        name = fields[4]
        break
    else:
        raise TranslateError("%s: no image line" % path)
    with open(rom_path, "rb") as handle:
        rom = handle.read()
    if source + size > len(rom):
        raise TranslateError("image range %06X+%X is past the end of the ROM"
                             % (source, size))
    image = rom[source:source + size]
    actual = hashlib.sha1(image).hexdigest()
    if actual != expected:
        raise TranslateError("image SHA-1 is %s, db/z80/image.txt says %s"
                             % (actual, expected))
    return image, base, name


def read_entries(db_dir):
    path = os.path.join(db_dir, "entries.txt")
    entries = []
    try:
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except FileNotFoundError:
        raise TranslateError("missing %s" % path)
    for number, line in enumerate(lines, 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split(None, 1)
        if len(fields) != 2:
            raise TranslateError("%s:%d: expected ADDRESS NAME" % (path, number))
        entries.append(int(fields[0], 16))
    if not entries:
        raise TranslateError("%s: no entries" % path)
    return entries


def read_selfmod(db_dir):
    path = os.path.join(db_dir, "selfmod.txt")
    ranges = []
    try:
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except FileNotFoundError:
        raise TranslateError("missing %s" % path)
    for number, line in enumerate(lines, 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split(None, 2)
        if len(fields) < 2:
            raise TranslateError("%s:%d: expected START END [reason]"
                                 % (path, number))
        start = int(fields[0], 16)
        end = int(fields[1], 16)
        if start >= end:
            raise TranslateError("%s:%d: empty range" % (path, number))
        reason = fields[2] if len(fields) > 2 else ""
        ranges.append((start, end, reason))
    return ranges


def operand_map(insns):
    table = {}
    for addr, insn in insns.items():
        for offset, kind in operand_byte_offsets(insn).items():
            table[(addr + offset) & 0xFFFF] = (addr, offset, kind)
    return table


def validate_selfmod(analysis, ranges):
    operands = operand_map(analysis.insns)
    written = {addr for _, addr, _ in analysis.code_writes}
    declared = set()
    for start, end, _ in ranges:
        for addr in range(start, end):
            if addr in declared:
                raise TranslateError("selfmod range covers %04X twice" % addr)
            declared.add(addr)
    for addr in sorted(written - declared):
        raise TranslateError(
            "%04X is written by the driver but is not in db/z80/selfmod.txt"
            % addr)
    for addr in sorted(declared - written):
        raise TranslateError(
            "db/z80/selfmod.txt lists %04X but the driver never writes it"
            % addr)
    for addr in sorted(written):
        if addr not in operands:
            raise TranslateError(
                "%04X is written but is not an operand byte of a translated "
                "instruction" % addr)
    return operands


def _byte_array(lines, name, data, size):
    lines.append("static const uint8_t %s[%d] = {" % (name, size))
    for offset in range(0, len(data), 16):
        chunk = data[offset:offset + 16]
        lines.append("  " + "".join("0x%02X, " % byte for byte in chunk).rstrip())
    lines.append("};")


def generate_driver(analysis, ranges, base, name):
    mutable = set()
    for start, end, _ in ranges:
        mutable.update(range(start, end))
    lines = ["/* generated by tools/z80/translate.py; do not edit */",
             '#include "z80.h"', ""]
    _byte_array(lines, "z80_image_bytes", analysis.image, len(analysis.image))
    lines.append("")
    lines.append("static const struct z80_mutable_range z80_image_mutable[] = {")
    if ranges:
        for start, end, reason in ranges:
            lines.append("  { 0x%04X, 0x%04X }," % (start, end))
    else:
        lines.append("  { 0, 0 },")
    lines.append("};")
    lines.append("")
    lines.append("void z80_driver_run(struct z80 *z);")
    lines.append("")
    lines.append("const struct z80_image z80_driver_image = {")
    lines.append("  .base = 0x%04X," % base)
    lines.append("  .size = 0x%04X," % len(analysis.image))
    lines.append("  .code_end = 0x%04X," % analysis.code_end)
    lines.append("  .bytes = z80_image_bytes,")
    lines.append("  .mutable_ranges = z80_image_mutable,")
    lines.append("  .mutable_count = %du," % len(ranges))
    lines.append("  .run = z80_driver_run,")
    lines.append("};")
    lines.append("")
    lines.extend(program_lines(analysis.insns, mutable, "z80_driver_run"))
    lines.append("")
    return "\n".join(lines)


def generate_coverage():
    cases = []
    for opcode in range(256):
        if opcode in (0xCB, 0xDD, 0xED, 0xFD):
            continue
        data = bytes([opcode, 0, 0, 0])
        try:
            insn = decode(data, 0)
        except Unsupported:
            continue
        cases.append(("main_%02X" % opcode, insn))
    for prefix, label in ((0xCB, "cb"), (0xED, "ed"), (0xDD, "dd"),
                          (0xFD, "fd")):
        for opcode in range(256):
            data = bytes([prefix, opcode, 0, 0])
            try:
                insn = decode(data, 0)
            except Unsupported:
                continue
            cases.append(("%s_%02X" % (label, opcode), insn))
    for prefix, label in ((0xDD, "ddcb"), (0xFD, "fdcb")):
        for opcode in range(256):
            data = bytes([prefix, 0xCB, 0x00, opcode])
            try:
                insn = decode(data, 0)
            except Unsupported:
                continue
            cases.append(("%s_%02X" % (label, opcode), insn))
    lines = ["/* generated by tools/z80/translate.py --coverage; do not edit */",
             '#include "z80.h"', ""]
    for index, (_, insn) in enumerate(cases):
        lines.extend(one_lines(insn, set(), "z80_cov_%03d" % index, 0x1000))
        lines.append("")
    counts = {}
    for name, _ in cases:
        group = name.split("_")[0]
        counts[group] = counts.get(group, 0) + 1
    return "\n".join(lines), counts, len(cases)


def _parse_hex_bytes(text):
    cleaned = text.replace(",", " ").replace("0x", " ").replace("0X", " ")
    try:
        return bytes.fromhex(cleaned)
    except ValueError:
        raise TranslateError("--one needs hex bytes, got %r" % text)


def run_translate(args):
    image, base, name = read_image(args.db, args.rom)
    entries = read_entries(args.db)
    ranges = read_selfmod(args.db)
    try:
        analysis = analyze(image, base, entries)
    except AnalysisError as error:
        raise TranslateError(str(error))
    try:
        validate_selfmod(analysis, ranges)
    except TranslateError:
        raise
    except Exception as error:
        raise TranslateError(str(error))
    report = analysis.report()
    summary = (
        "image=%d code=%d data=%d instructions=%d entries=%d indirect=%d "
        "code_writes=%d ports=%d ym=%d bank=%d psg=%d mailbox=%d\n"
        % (len(image), analysis.code_bytes, analysis.data_bytes,
           analysis.instructions, len(entries), len(analysis.indirect),
           len(analysis.code_writes), len(analysis.ports),
           len(analysis.accesses_of("ym")), len(analysis.accesses_of("bank")),
           len(analysis.accesses_of("psg")),
           len(analysis.accesses_of("mailbox"))))
    os.makedirs(args.out, exist_ok=True)
    with open(os.path.join(args.out, "analysis.txt"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write(report)
    os.makedirs(args.gen, exist_ok=True)
    source = generate_driver(analysis, ranges, base, name)
    path = os.path.join(args.gen, "z80_driver.c")
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(source)
    sys.stdout.write(summary)
    if not args.quiet:
        print("wrote %s" % os.path.join(args.out, "analysis.txt"))
        print("wrote %s" % path)
    return 0


def run_one(args):
    data = _parse_hex_bytes(args.one)
    at = int(args.at, 16)
    try:
        insn = decode(data, at, at)
    except Unsupported as error:
        raise TranslateError(str(error))
    except Exception as error:
        raise TranslateError("cannot decode %r at %04X: %s" % (data, at, error))
    lines = ["/* generated by tools/z80/translate.py --one; do not edit */",
             '#include "z80.h"', ""]
    lines.extend(one_lines(insn, set(), args.name, at))
    lines.append("")
    text = "\n".join(lines)
    if args.out:
        os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
        with open(args.out, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
        print("wrote %s: %s" % (args.out, insn.text))
    else:
        sys.stdout.write(text)
    return 0


def run_coverage(args):
    text, counts, total = generate_coverage()
    if args.out:
        os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
        with open(args.out, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
    else:
        sys.stdout.write(text)
    parts = " ".join("%s=%d" % (key, counts[key]) for key in
                     ("main", "cb", "ed", "dd", "fd", "ddcb", "fdcb")
                     if key in counts)
    print("coverage %s total=%d" % (parts, total))
    return 0


def main(argv):
    parser = argparse.ArgumentParser(prog="tools/z80/translate.py")
    parser.add_argument("--rom", default="rom/ristar.md")
    parser.add_argument("--db", default="db/z80")
    parser.add_argument("--out", default="build/z80")
    parser.add_argument("--gen", default="build/gen/z80")
    parser.add_argument("--one")
    parser.add_argument("--at", default="1000")
    parser.add_argument("--name", default="z80_one")
    parser.add_argument("--coverage", action="store_true")
    parser.add_argument("--quiet", action="store_true")
    args = parser.parse_args(argv)
    try:
        if args.one is not None:
            return run_one(args)
        if args.coverage:
            return run_coverage(args)
        return run_translate(args)
    except (TranslateError, EmitError, AnalysisError) as error:
        print("FAIL: z80-translate %s" % error)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
