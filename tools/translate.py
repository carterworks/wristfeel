#!/usr/bin/env python3
"""Translate the whole game image into C, one function per 68000 function.

    python3 tools/translate.py --rom rom/ristar.md --db db --out build/gen \
        --replacements src/game/replacements.txt [--segment BASE:FILE[:NAME] ...]

The same run writes the record-all tree for the verifier, by default to
`<parent of --out>/verify/gen`, and `functions.json` and `deferred.txt` next
to the game tree.
"""

import argparse
import json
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
    from m68k import deferral
    from m68k.cycles import opcode_table
    from m68k.image import Image
    from m68k.program import (
        Program,
        hardware_address,
        mask,
        writes_sr,
    )
except Exception as error:
    print("FAIL: translate (cannot import tools/m68k: %s)" % error)
    sys.exit(1)

load_families()

MAX_INSTRUCTIONS_PER_FILE = 2500
MAX_LUMP_CLOCKS = 1120

_HEADER = '#include "gen.h"\n'


class Replacement:
    __slots__ = ("addr", "symbol", "sync")

    def __init__(self, addr, symbol, sync):
        self.addr = addr
        self.symbol = symbol
        self.sync = sync


class SyncListError(ValueError):
    pass


def _parse_sync(path, number, field):
    if not field.startswith("sync="):
        raise ValueError("%s:%d: expected sync= as the third field" % (path, number))
    text = field[len("sync="):]
    points = []
    if text:
        for item in text.split(","):
            if not item:
                raise ValueError("%s:%d: empty sync address" % (path, number))
            try:
                point = mask(int(item, 16))
            except ValueError:
                raise ValueError("%s:%d: invalid sync address %r" % (path, number, item))
            points.append(point)
    if len(set(points)) != len(points):
        raise ValueError("%s:%d: duplicate sync address" % (path, number))
    return tuple(points)


def read_replacements(path, image=None, no_hand=False):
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
        if len(fields) not in (2, 3):
            raise ValueError(
                "%s:%d: expected ADDRESS SYMBOL [sync=A,B,...]" % (path, number)
            )
        if no_hand and len(fields) == 3:
            continue
        try:
            addr = mask(int(fields[0], 16))
        except ValueError:
            raise ValueError("%s:%d: invalid address" % (path, number))
        if addr in table:
            raise ValueError("%s:%d: %06X is listed twice" % (path, number, addr))
        sync = _parse_sync(path, number, fields[2]) if len(fields) == 3 else None
        if image is not None:
            inside = image.contains(addr)
            if inside and sync is None:
                raise ValueError(
                    "%s:%d: %06X is inside the image, so it needs an explicit "
                    "sync= field (write sync= when the entry is the only sync "
                    "point)" % (path, number, addr)
                )
            if not inside and sync is not None:
                raise ValueError(
                    "%s:%d: %06X is outside the image and has no translated "
                    "body, so it cannot have a sync= field" % (path, number, addr)
                )
        table[addr] = Replacement(addr, fields[1], sync)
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
            extra.append("%06X replacement %s" % (addr, replacements[addr].symbol))
    if not extra:
        return db_dir, None
    directory = tempfile.mkdtemp(prefix="translate-db-")
    for name in ("entries.txt", "indirect.txt", "indirect_sites.txt", "names.json"):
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
                "entry": entry,
                "instructions": 0,
                "segments": [],
                "body": None,
                "wrapper": program.external_wrapper_code(
                    entry, program.replacements[entry]
                ),
            })
            continue
        units.append({
            "entry": entry,
            "instructions": len(function.insns),
            "segments": program.segments_of(function),
            "body": program.function_body(function),
            "wrapper": program.game_wrapper_code(entry),
        })
    return units


def renamed_body(body, name):
    lines = list(body)
    lines[1] = "void %s(struct cpu *c)" % name
    return lines


def write_text(path, text):
    """Write `text` unless the file already holds it.

    Every generated object depends on gen.h and on its own file, so keeping
    the time stamp of an unchanged file is what lets a translate run that
    changes one function recompile only what changed.
    """
    try:
        with open(path, "r", encoding="utf-8", newline="") as handle:
            if handle.read() == text:
                return
    except FileNotFoundError:
        pass
    temporary = path + ".tmp"
    with open(temporary, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    os.replace(temporary, path)


def write_function_files(program, out_dir, units, record_all):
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
            if unit["body"] is None:
                lines.extend(unit["wrapper"])
                continue
            if record_all:
                lines.extend(renamed_body(
                    unit["body"], "orig_%06X" % unit["entry"]
                ))
                lines.extend(program.record_wrapper_code(unit["entry"]))
            else:
                lines.extend(unit["body"])
                lines.extend(unit["wrapper"])
        write_text(os.path.join(out_dir, name), "\n".join(lines) + "\n")
        files.append(name)

    for unit in units:
        if current and count + unit["instructions"] > MAX_INSTRUCTIONS_PER_FILE:
            flush()
            current = []
            count = 0
        current.append(unit)
        count += unit["instructions"]
    flush()
    for name in os.listdir(out_dir):
        if re.fullmatch(r"gen_\d{3}\.c", name) and name not in files:
            os.remove(os.path.join(out_dir, name))
    return files


def write_header(program, out_dir, record_all):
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
    if record_all:
        lines.extend([
            "void m68k_record_enter(uint32_t pc, struct cpu *c);",
            "void m68k_record_leave(uint32_t pc, struct cpu *c);",
            "",
        ])
    lines.extend(program.prototypes(record_all))
    lines.append("")
    lines.append("#endif")
    write_text(os.path.join(out_dir, "gen.h"), "\n".join(lines) + "\n")


def write_functab(program, out_dir):
    lines = [_HEADER, "const struct m68k_func m68k_functab[] = {"]
    for entry in program.entries():
        lines.append("  { 0x%06Xu, fn_%06X }," % (entry, entry))
    lines.append("};")
    lines.append(
        "const unsigned m68k_functab_len = "
        "sizeof m68k_functab / sizeof m68k_functab[0];"
    )
    write_text(os.path.join(out_dir, "gen_functab.c"), "\n".join(lines) + "\n")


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
    write_text(os.path.join(out_dir, "gen_cycles.c"), "\n".join(lines) + "\n")


def write_report(program, files, deferred, out_dir):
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
    lines.append("deferred instructions: %d" % len(deferred))
    text = "\n".join(lines) + "\n"
    with open(os.path.join(out_dir, "translate_report.txt"), "w",
              encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    return text


def _components(edges):
    nodes = set(edges)
    for targets in edges.values():
        nodes.update(targets)
    order = []
    seen = set()
    for start in sorted(nodes):
        if start in seen:
            continue
        seen.add(start)
        stack = [(start, iter(edges.get(start, ())))]
        while stack:
            node, targets = stack[-1]
            for target in targets:
                if target not in seen:
                    seen.add(target)
                    stack.append((target, iter(edges.get(target, ()))))
                    break
            else:
                order.append(node)
                stack.pop()
    reverse = {node: [] for node in nodes}
    for node, targets in edges.items():
        for target in targets:
            reverse.setdefault(target, []).append(node)
    components = []
    assigned = set()
    for start in reversed(order):
        if start in assigned:
            continue
        assigned.add(start)
        component = []
        stack = [start]
        while stack:
            node = stack.pop()
            component.append(node)
            for source in reverse.get(node, ()):
                if source not in assigned:
                    assigned.add(source)
                    stack.append(source)
        components.append(component)
    return components


def _is_cycle(component, edges):
    if len(component) > 1:
        return True
    node = component[0]
    return node in edges.get(node, ())


def _check_cycles(program, function, sync):
    graph = program.function_graph(function)
    edges = {}
    for addr, successors in graph["edges"].items():
        if addr in sync:
            continue
        targets = [target for _, target in successors if target not in sync]
        if targets:
            edges[addr] = targets
    for component in _components(edges):
        if _is_cycle(component, edges):
            raise SyncListError(
                "function %06X: control-flow cycle through %06X has no sync "
                "point" % (function.entry, min(component))
            )


def _lump_successors(function, insn, sync):
    insns = function.insns
    next_addr = insn.addr + insn.length
    flow = insn.flow
    successors = []
    if flow == "next":
        if next_addr in insns:
            successors.append(next_addr)
    elif flow == "cond":
        if next_addr in insns:
            successors.append(next_addr)
        target = mask(insn.target)
        if target in insns:
            successors.append(target)
    elif flow == "jump":
        target = mask(insn.target)
        if target in insns:
            successors.append(target)
    return [addr for addr in successors if addr not in sync]


def _charged_cost(program, function, addr):
    cost, has_extra, max_extra = program.costs[addr]
    if has_extra and max_extra is None:
        raise SyncListError(
            "function %06X: instruction %06X has a data-dependent extra this "
            "tool cannot bound; make it a sync point"
            % (function.entry, addr)
        )
    return cost + (max_extra or 0)


def _lump_cost(program, function, sync, start):
    color = {start: 1}
    order = []
    stack = [(start, iter(_lump_successors(
        function, function.insns[start], sync
    )))]
    while stack:
        addr, successors = stack[-1]
        for successor in successors:
            if color.get(successor) == 1:
                raise SyncListError(
                    "function %06X: control-flow cycle through %06X has no "
                    "sync point" % (function.entry, successor)
                )
            if successor not in color:
                color[successor] = 1
                stack.append((successor, iter(_lump_successors(
                    function, function.insns[successor], sync
                ))))
                break
        else:
            color[addr] = 2
            order.append(addr)
            stack.pop()
    best = {}
    for addr in order:
        total = _charged_cost(program, function, addr)
        tail = 0
        for successor in _lump_successors(function, function.insns[addr], sync):
            if best[successor] > tail:
                tail = best[successor]
        best[addr] = total + tail
    return best[start]


def validate_sync_lists(program, replacements):
    deferred = set()
    for addr in sorted(replacements):
        if addr not in program.functions:
            continue
        item = replacements[addr]
        function = program.functions[addr]
        sync = set(item.sync or ())
        if addr in sync:
            raise SyncListError(
                "function %06X: sync= lists the entry %06X; the entry is "
                "always a sync point and is not listed" % (addr, addr)
            )
        for point in sorted(sync):
            if point not in function.insns:
                raise SyncListError(
                    "function %06X: sync point %06X is not an instruction "
                    "start" % (addr, point)
                )
            if point in program.entries():
                raise SyncListError(
                    "function %06X: sync point %06X is a function table "
                    "entry; entering the hand-written body at an interior "
                    "sync point is not supported" % (addr, point)
                )
        for instruction_addr, insn in function.insns.items():
            if instruction_addr == addr or instruction_addr in sync:
                continue
            hardware = hardware_address(insn)
            if hardware is not None:
                raise SyncListError(
                    "function %06X: instruction %06X accesses hardware "
                    "address %06X but is not a sync point"
                    % (addr, instruction_addr, hardware)
                )
            if writes_sr(insn):
                raise SyncListError(
                    "function %06X: instruction %06X writes SR but is not a "
                    "sync point" % (addr, instruction_addr)
                )
        _check_cycles(program, function, sync | {addr})
        starts = set(sync)
        starts.add(addr)
        for insn in function.insns.values():
            if insn.flow in ("call", "callind"):
                continuation = insn.addr + insn.length
                if continuation in function.insns:
                    starts.add(continuation)
        for start in sorted(starts):
            total = _lump_cost(program, function, sync | {addr}, start)
            if total > MAX_LUMP_CLOCKS:
                raise SyncListError(
                    "function %06X: cost from %06X to the next sync point, "
                    "call or exit is %d master clocks, more than %d (add a "
                    "sync point)"
                    % (addr, start, total, MAX_LUMP_CLOCKS)
                )
        deferred.update(
            instruction_addr
            for instruction_addr in function.insns
            if instruction_addr != addr and instruction_addr not in sync
        )
    return sorted(deferred)


def write_metadata(data, out_dir):
    write_text(os.path.join(out_dir, "functions.json"),
               json.dumps(data, separators=(",", ":")) + "\n")


def write_deferred(deferred, out_dir):
    write_text(os.path.join(out_dir, "deferred.txt"), deferral.format_set(deferred))


def default_verify_out(out_dir):
    parent = os.path.dirname(os.path.abspath(out_dir))
    return os.path.join(parent, "verify", "gen")


def sync_points_of(replacements):
    return {
        point: addr
        for addr, item in replacements.items()
        for point in item.sync or ()
    }


def translate(rom, db_dir, out_dir, segments=(), replacements_path=None,
              verify_out=None, no_hand=False):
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

    replacements = read_replacements(replacements_path, image, no_hand)
    prepared_db, temp_db = prepare_db(db_dir, image, replacements)
    try:
        analysis = analyze(image, prepared_db)
    finally:
        if temp_db is not None:
            shutil.rmtree(temp_db, ignore_errors=True)

    pc_highs = infer_pc_highs(analysis)
    pc_highs.update(explicit_highs)
    program = Program(analysis, replacements, pc_highs)
    units = function_units(program)
    deferred = validate_sync_lists(program, replacements)
    metadata = program.metadata()
    try:
        deferral.check(metadata["functions"], deferred,
                       sync_points_of(replacements))
    except deferral.DeferralError as error:
        raise SyncListError("deferral set: %s" % error)
    if verify_out is None:
        verify_out = default_verify_out(out_dir)

    os.makedirs(out_dir, exist_ok=True)
    write_header(program, out_dir, False)
    files = write_function_files(program, out_dir, units, False)
    write_functab(program, out_dir)
    write_cycles(out_dir)
    write_metadata(metadata, out_dir)
    write_deferred(deferred, out_dir)
    report = write_report(program, files, deferred, out_dir)

    os.makedirs(verify_out, exist_ok=True)
    write_header(program, verify_out, True)
    write_function_files(program, verify_out, units, True)
    write_functab(program, verify_out)
    write_cycles(verify_out)
    return program, files, report


def main(argv):
    parser = argparse.ArgumentParser(prog="translate.py",
                                     description="translate the 68000 image to C")
    parser.add_argument("--rom", required=True)
    parser.add_argument("--db", default="db")
    parser.add_argument("--out", default="build/gen")
    parser.add_argument("--verify-out")
    parser.add_argument("--segment", action="append", default=[])
    parser.add_argument("--replacements")
    parser.add_argument("--no-hand", action="store_true")
    parser.add_argument("--quiet", action="store_true")
    args = parser.parse_args(argv)

    started = time.monotonic()
    try:
        program, files, report = translate(
            args.rom, args.db, args.out, args.segment, args.replacements,
            args.verify_out, args.no_hand,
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
