#!/usr/bin/env python3
"""Translate the whole game image into C, one function per 68000 function.

    python3 tools/translate.py --rom rom/ristar.md --db db --out build/gen \
        --replacements src/game/replacements.txt [--segment BASE:FILE[:NAME] ...]
"""

import argparse
import os
import re
import shutil
import sys
import tempfile
import time

try:
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from m68k.families import load_families
    from m68k.analysis import analyze
    from m68k.cycles import opcode_table
    from m68k.image import Image
    from m68k.program import Program
except Exception as error:
    print("FAIL: translate (cannot import tools/m68k: %s)" % error)
    sys.exit(1)

load_families()

MAX_INSTRUCTIONS_PER_FILE = 2500

_HEADER = '#include "gen.h"\n'


def mask(addr):
    return addr & 0xFFFFFF


def read_replacements(path):
    table = {}
    if not path:
        return table
    try:
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except FileNotFoundError:
        return table
    for number, line in enumerate(lines, 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if len(fields) != 2:
            raise ValueError("%s:%d: expected ADDRESS SYMBOL" % (path, number))
        try:
            addr = mask(int(fields[0], 16))
        except ValueError:
            raise ValueError("%s:%d: invalid address" % (path, number))
        table[addr] = fields[1]
    return table


def _read_text(path):
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return handle.read()
    except FileNotFoundError:
        return ""


def infer_pc_highs(analysis):
    """Logical high byte of each RAM segment's program counter.

    The 68000 keeps all 32 bits of a jump target, so a segment entered by
    `jmp $9000.w` runs at $FFFF9000 and its PC-relative operands and pushed
    return addresses use the high byte $FF.  A static transfer from outside
    the segment is the evidence; a segment whose transfers disagree keeps 0.
    """
    found = {}
    for function in analysis.functions.values():
        source = analysis.image.segment_of(function.entry)
        for insn in function.insns.values():
            if insn.target is None:
                continue
            target = insn.target & 0xFFFFFF
            target_segment = analysis.image.segment_of(target)
            if target_segment is None or target_segment is source:
                continue
            if target_segment.base == 0:
                continue
            high = (insn.target >> 24) & 0xFF
            found.setdefault(target_segment.base, set()).add(high)
    return {
        base: next(iter(values))
        for base, values in found.items()
        if len(values) == 1
    }


def prepare_db(db_dir, image, replacements):
    """Make sure every in-image replacement address is a known function entry.

    The analysis database is the only way to add entries, and the database is
    a committed input, so a temporary copy is used instead of editing it.
    """
    extra = []
    for addr in sorted(replacements):
        if image.contains(addr):
            extra.append("%06X replacement %s" % (addr, replacements[addr]))
    if not extra:
        return db_dir, None
    directory = tempfile.mkdtemp(prefix="translate-db-")
    for name in ("entries.txt", "indirect.txt", "names.json"):
        source = os.path.join(db_dir, name) if db_dir else None
        text = _read_text(source) if source else ""
        if name == "entries.txt":
            if text and not text.endswith("\n"):
                text += "\n"
            text += "\n".join(extra) + "\n"
        elif not text and name == "names.json":
            text = '{"functions": {}, "ram": {}}\n'
        with open(os.path.join(directory, name), "w", encoding="utf-8",
                  newline="\n") as handle:
            handle.write(text)
    return directory, directory


def segment_arrays(segments):
    lines = []
    for segment in segments:
        name = "seg_%06X_expected" % segment.base
        data = segment.data
        lines.append("static const uint8_t %s[%du] = {" % (name, len(data)))
        for offset in range(0, len(data), 16):
            chunk = data[offset:offset + 16]
            lines.append("  " + "".join("0x%02X, " % byte for byte in chunk).rstrip())
        lines.append("};")
    return lines


def function_units(program):
    units = []
    for entry in program.entries():
        function = program.functions.get(entry)
        if function is None:
            units.append({
                "instructions": 0,
                "segments": [],
                "lines": program.wrapper_code(entry, program.replacements[entry]),
            })
            continue
        segments = program.segments_of(function)
        units.append({
            "instructions": len(function.insns),
            "segments": segments,
            "lines": program.function_code(function),
        })
    return units


def write_function_files(program, out_dir):
    for name in os.listdir(out_dir):
        if re.fullmatch(r"gen_\d{3}\.c", name):
            os.remove(os.path.join(out_dir, name))
    units = function_units(program)
    files = []
    current = []
    count = 0

    def flush():
        if not current:
            return
        name = "gen_%03d.c" % len(files)
        segments = []
        for unit in current:
            for segment in unit["segments"]:
                if segment not in segments:
                    segments.append(segment)
        lines = [_HEADER]
        arrays = segment_arrays(segments)
        if arrays:
            lines.extend(arrays)
            lines.append("")
        for unit in current:
            lines.extend(unit["lines"])
        with open(os.path.join(out_dir, name), "w", encoding="utf-8",
                  newline="\n") as handle:
            handle.write("\n".join(lines) + "\n")
        files.append(name)

    for unit in units:
        if current and count + unit["instructions"] > MAX_INSTRUCTIONS_PER_FILE:
            flush()
            current = []
            count = 0
        current.append(unit)
        count += unit["instructions"]
    flush()
    return files


def write_header(program, out_dir):
    lines = [
        "#ifndef RISTAR_GEN_H",
        "#define RISTAR_GEN_H",
        "",
        "#include <stdint.h>",
        "#include <string.h>",
        "",
        '#include "m68k.h"',
        '#include "bus.h"',
        "",
        "extern const uint8_t m68k_opcode_cycles[65536];",
        "",
    ]
    lines.extend(program.prototypes())
    lines.append("")
    lines.append("#endif")
    with open(os.path.join(out_dir, "gen.h"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


def write_functab(program, out_dir):
    lines = [_HEADER, "const struct m68k_func m68k_functab[] = {"]
    for entry in program.entries():
        lines.append("  { 0x%06Xu, fn_%06X }," % (entry, entry))
    lines.append("};")
    lines.append(
        "const unsigned m68k_functab_len = "
        "sizeof m68k_functab / sizeof m68k_functab[0];"
    )
    with open(os.path.join(out_dir, "gen_functab.c"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


def write_cycles(out_dir):
    table = opcode_table()
    lines = [
        "#include <stdint.h>",
        "",
        "const uint8_t m68k_opcode_cycles[65536] = {",
    ]
    for offset in range(0, len(table), 16):
        chunk = table[offset:offset + 16]
        lines.append("  " + "".join("%d, " % byte for byte in chunk).rstrip())
    lines.append("};")
    with open(os.path.join(out_dir, "gen_cycles.c"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


def write_report(program, files, out_dir):
    untranslated = program.stats.untranslated
    lines = [
        "functions: %d" % len(program.entries()),
        "instructions: %d" % program.stats.instructions,
        "untranslated instructions: %d" % sum(untranslated.values()),
    ]
    for op in sorted(untranslated, key=lambda name: (-untranslated[name], name)):
        lines.append("untranslated %s: %d" % (op, untranslated[op]))
    lines.append("tail calls: %d" % program.stats.tail_calls)
    lines.append("calls through m68k_jump: %d" % program.stats.jump_calls)
    lines.append("files: %d" % len(files))
    text = "\n".join(lines) + "\n"
    with open(os.path.join(out_dir, "translate_report.txt"), "w",
              encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    return text


def translate(rom, db_dir, out_dir, segments=(), replacements=None):
    image = Image.from_rom(rom)
    explicit_highs = {}
    for spec in segments:
        fields = spec.split(":")
        if len(fields) not in (2, 3, 4):
            raise ValueError("--segment needs BASE:FILE[:NAME[:PC_HIGH]], got %r" % spec)
        base = int(fields[0], 16)
        with open(fields[1], "rb") as handle:
            data = handle.read()
        name = fields[2] if len(fields) >= 3 else os.path.basename(fields[1])
        image.add_segment(base, data, name)
        if len(fields) == 4:
            explicit_highs[base & 0xFFFFFF] = int(fields[3], 16) & 0xFF

    prepared_db, temp_db = prepare_db(db_dir, image, replacements or {})
    try:
        analysis = analyze(image, prepared_db)
    finally:
        if temp_db is not None:
            shutil.rmtree(temp_db, ignore_errors=True)

    pc_highs = infer_pc_highs(analysis)
    pc_highs.update(explicit_highs)
    program = Program(analysis, replacements, pc_highs)
    os.makedirs(out_dir, exist_ok=True)
    write_header(program, out_dir)
    files = write_function_files(program, out_dir)
    write_functab(program, out_dir)
    write_cycles(out_dir)
    report = write_report(program, files, out_dir)
    return program, files, report


def main(argv):
    parser = argparse.ArgumentParser(prog="translate.py",
                                     description="translate the 68000 image to C")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--db", default="db")
    parser.add_argument("--out", default="build/gen")
    parser.add_argument("--segment", action="append", default=[])
    parser.add_argument("--replacements")
    parser.add_argument("--quiet", action="store_true")
    args = parser.parse_args(argv)

    started = time.monotonic()
    try:
        replacements = read_replacements(args.replacements)
        program, files, report = translate(
            args.rom, args.db, args.out, args.segment, replacements
        )
    except Exception as error:
        print("FAIL: translate %s: %s" % (type(error).__name__, error))
        return 1
    elapsed = time.monotonic() - started
    if not args.quiet:
        sys.stdout.write(report)
        print("generation time: %.2f s" % elapsed)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
