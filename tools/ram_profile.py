#!/usr/bin/env python3
"""Static profile of every absolute work-RAM and hardware access.

Decoding is not redone here: the function list comes from the same recursive
descent the translator uses, and each function's decoded instructions carry
their operands.  The output feeds the naming database (tools/names.py) and the
structure-layout work, so it is written as JSON plus a readable summary.

    python3 tools/ram_profile.py --rom rom/ristar.md --db db \
        --segment FF9000:build/gen/ramcode_ff9000.bin:ff9000
"""

import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from m68k.analysis import analyze
from m68k.image import Image, mask

RAM_START = 0xFF0000
RAM_END = 0xFFFFFF
HARDWARE_START = 0xA00000
HARDWARE_END = 0xDFFFFF

READ = "read"
WRITE = "write"
RMW = "rmw"
ADDRESS = "address"

WRITE_ONLY_OPS = frozenset({"move_from_sr", "scc", "clr"})
READ_DST_OPS = frozenset({"cmpi", "tst", "btst"})
READ_SRC_OPS = frozenset({
    "move_to_sr", "move_to_ccr", "adda", "suba", "cmp", "cmpa", "chk",
    "cmpm", "link",
})
RMW_DST_OPS = frozenset({
    "add", "sub", "and", "or", "eor", "addi", "subi", "andi", "ori", "eori",
    "addq", "subq", "neg", "negx", "not", "nbcd", "tas", "bset", "bclr",
    "bchg", "asl", "asr", "lsl", "lsr", "rol", "ror", "roxl", "roxr",
})
ADDRESS_SRC_OPS = frozenset({"lea", "pea", "jmp", "jsr"})

ROLE_ORDER = {READ: 0, WRITE: 1, RMW: 2, ADDRESS: 3}


def operand_role(insn, side):
    op = insn.op
    if op in ADDRESS_SRC_OPS:
        return ADDRESS if side == "src" else None
    if op == "movem":
        to_memory = insn.extra.get("to_mem", False)
        return WRITE if (to_memory and side == "dst") else (
            READ if (not to_memory and side == "src") else None
        )
    if op in ("move", "movea"):
        return READ if side == "src" else WRITE
    if op in WRITE_ONLY_OPS:
        return WRITE if side == "dst" else None
    if op in READ_DST_OPS:
        return READ if side == "dst" else None
    if op in READ_SRC_OPS:
        return READ if side == "src" else None
    if op in RMW_DST_OPS:
        return RMW if side == "dst" else READ
    return None


def access_size(insn, role):
    if role == ADDRESS:
        return 4
    return insn.size or 2


def absolute_target(ea):
    if ea is None or ea.mode not in ("absw", "absl"):
        return None
    return mask(ea.value)


def in_ram(addr):
    return RAM_START <= addr <= RAM_END


def in_hardware(addr):
    return HARDWARE_START <= addr <= HARDWARE_END


def immediate_address_target(insn):
    if insn.op not in ("move", "movea") or insn.size != 4:
        return None
    if insn.src is None or insn.src.mode != "imm":
        return None
    value = mask(insn.src.value)
    if in_ram(value) or in_hardware(value):
        return value
    return None


def instruction_accesses(insn):
    found = []
    for side in ("src", "dst"):
        operand = getattr(insn, side)
        role = operand_role(insn, side)
        if role is None:
            continue
        target = absolute_target(operand)
        if target is not None:
            found.append((target, role, access_size(insn, role)))
    target = immediate_address_target(insn)
    if target is not None:
        found.append((target, ADDRESS, 4))
    seen = set()
    unique = []
    for item in found:
        if item not in seen:
            seen.add(item)
            unique.append(item)
    return unique


def base_offsets(insn):
    found = []
    for side in ("src", "dst"):
        operand = getattr(insn, side)
        role = operand_role(insn, side)
        if role is None or operand is None:
            continue
        if operand.mode == "disp":
            found.append((operand.reg, operand.disp, access_size(insn, role), role))
        elif operand.mode == "index":
            found.append((operand.reg, operand.disp, access_size(insn, role), role))
        elif operand.mode == "ind":
            found.append((operand.reg, 0, access_size(insn, role), role))
    return found


class AddressRecord:
    __slots__ = ("accesses", "sizes", "readers", "writers")

    def __init__(self):
        self.accesses = []
        self.sizes = {}
        self.readers = set()
        self.writers = set()


def hex6(value):
    return "%06X" % value


def add_access(table, target, entry, pc, role, size):
    record = table.get(target)
    if record is None:
        record = AddressRecord()
        table[target] = record
    record.accesses.append((entry, pc, role, size))
    record.sizes[size] = record.sizes.get(size, 0) + 1
    if role in (READ, RMW):
        record.readers.add(entry)
    if role in (WRITE, RMW):
        record.writers.add(entry)


def build_profile(analysis):
    ram = {}
    hardware = {}
    functions = {}
    for entry in sorted(analysis.functions):
        function = analysis.functions[entry]
        ram_rows = []
        hardware_rows = []
        offsets = []
        for pc in sorted(function.insns):
            insn = function.insns[pc]
            for target, role, size in instruction_accesses(insn):
                if in_ram(target):
                    add_access(ram, target, entry, pc, role, size)
                    ram_rows.append((target, role, size, pc))
                elif in_hardware(target):
                    add_access(hardware, target, entry, pc, role, size)
                    hardware_rows.append((target, role, size, pc))
            for base, offset, size, role in base_offsets(insn):
                offsets.append((base, offset, size, role, pc))
        functions[entry] = {
            "name": function.name,
            "insns": len(function.insn_lengths),
            "ram": ram_rows,
            "hardware": hardware_rows,
            "offsets": offsets,
        }
    return ram, hardware, functions


def sorted_accesses(record):
    return sorted(
        record.accesses,
        key=lambda row: (row[1], ROLE_ORDER[row[2]], row[3], row[0]),
    )


def record_to_json(record):
    readers = sorted(record.readers)
    writers = sorted(record.writers)
    counts = {READ: 0, WRITE: 0, RMW: 0, ADDRESS: 0}
    for _, _, role, _ in record.accesses:
        counts[role] += 1
    return {
        "accesses": counts[READ] + counts[WRITE] + counts[RMW] + counts[ADDRESS],
        "read": counts[READ],
        "write": counts[WRITE],
        "rmw": counts[RMW],
        "address": counts[ADDRESS],
        "sizes": {str(size): count for size, count in sorted(record.sizes.items())},
        "readers": [hex6(entry) for entry in readers],
        "writers": [hex6(entry) for entry in writers],
        "reader_functions": len(readers),
        "writer_functions": len(writers),
        "address_functions": len({
            entry for entry, _, role, _ in record.accesses if role == ADDRESS
        }),
        "functions": [hex6(entry) for entry in sorted(record.readers | record.writers)],
        "uses": [
            [hex6(entry), hex6(pc), role, size]
            for entry, pc, role, size in sorted_accesses(record)
        ],
    }


def table_to_json(table):
    return {
        hex6(addr): record_to_json(record)
        for addr, record in sorted(table.items())
    }


def function_to_json(item):
    return {
        "name": item["name"],
        "insns": item["insns"],
        "ram": [
            [hex6(addr), role, size, hex6(pc)]
            for addr, role, size, pc in item["ram"]
        ],
        "hardware": [
            [hex6(addr), role, size, hex6(pc)]
            for addr, role, size, pc in item["hardware"]
        ],
        "offsets": [
            ["a%d" % base, offset, size, role, hex6(pc)]
            for base, offset, size, role, pc in item["offsets"]
        ],
    }


def join_functions(entries, limit=8):
    entries = sorted(entries)
    text = ",".join(hex6(entry) for entry in entries[:limit])
    if len(entries) > limit:
        text += ",+%d" % (len(entries) - limit)
    return text or "-"


ROLE_LETTER = {READ: "r", WRITE: "w", RMW: "m", ADDRESS: "a"}


def format_offsets(offsets, limit=8):
    if not offsets:
        return "-"
    unique = []
    seen = set()
    for base, offset, size, role, _ in sorted(offsets):
        key = (base, offset, size, role)
        if key in seen:
            continue
        seen.add(key)
        unique.append(key)
    text = ",".join(
        "a%d:%+d%s" % (base, offset, ROLE_LETTER[role])
        for base, offset, _, role in unique[:limit]
    )
    if len(unique) > limit:
        text += ",+%d" % (len(unique) - limit)
    return text


def summary_lines(ram, hardware, functions, top):
    total_insns = sum(item["insns"] for item in functions.values())
    no_ram = [entry for entry, item in functions.items() if not item["ram"]]
    no_absolute = [
        entry for entry, item in functions.items()
        if not item["ram"] and not item["hardware"]
    ]
    ram_accesses = sum(len(item["ram"]) for item in functions.values())
    hardware_accesses = sum(len(item["hardware"]) for item in functions.values())
    lines = [
        "functions: %d, instructions in function bodies: %d"
        % (len(functions), total_insns),
        "ram: distinct addresses=%d accesses=%d" % (len(ram), ram_accesses),
        "hardware: distinct addresses=%d accesses=%d"
        % (len(hardware), hardware_accesses),
        "functions with no absolute ram access: %d" % len(no_ram),
        "functions with no absolute access at all: %d" % len(no_absolute),
        "",
        "top %d ram addresses by access count:" % top,
    ]
    ranked = sorted(ram.items(), key=lambda pair: (-len(pair[1].accesses), pair[0]))
    for addr, record in ranked[:top]:
        sizes = ",".join(
            "%d:%d" % (size, count) for size, count in sorted(record.sizes.items())
        )
        functions_text = join_functions(record.readers | record.writers)
        lines.append(
            "  %s accesses=%d read=%d write=%d rmw=%d address=%d "
            "address_functions=%d sizes=%s functions=%s"
            % (
                hex6(addr),
                len(record.accesses),
                sum(1 for row in record.accesses if row[2] == READ),
                sum(1 for row in record.accesses if row[2] == WRITE),
                sum(1 for row in record.accesses if row[2] == RMW),
                sum(1 for row in record.accesses if row[2] == ADDRESS),
                len({entry for entry, _, role, _ in record.accesses
                     if role == ADDRESS}),
                sizes,
                functions_text,
            )
        )
    lines.append("")
    lines.append("all ram addresses:")
    for addr, record in sorted(ram.items()):
        accesses = sorted_accesses(record)
        first = accesses[0]
        lines.append(
            "  %s accesses=%d read=%d write=%d rmw=%d address=%d sizes=%s "
            "reader_functions=%d writer_functions=%d readers=%s writers=%s "
            "first=%s:%s"
            % (
                hex6(addr),
                len(record.accesses),
                sum(1 for row in record.accesses if row[2] == READ),
                sum(1 for row in record.accesses if row[2] == WRITE),
                sum(1 for row in record.accesses if row[2] == RMW),
                sum(1 for row in record.accesses if row[2] == ADDRESS),
                ",".join(
                    "%d:%d" % (size, count)
                    for size, count in sorted(record.sizes.items())
                ),
                len(record.readers),
                len(record.writers),
                join_functions(record.readers),
                join_functions(record.writers),
                hex6(first[0]),
                first[2],
            )
        )
    lines.append("")
    lines.append("all hardware addresses:")
    for addr, record in sorted(hardware.items()):
        lines.append(
            "  %s accesses=%d read=%d write=%d sizes=%s functions=%s"
            % (
                hex6(addr),
                len(record.accesses),
                sum(1 for row in record.accesses if row[2] == READ),
                sum(1 for row in record.accesses if row[2] == WRITE),
                ",".join(
                    "%d:%d" % (size, count)
                    for size, count in sorted(record.sizes.items())
                ),
                join_functions(record.readers | record.writers),
            )
        )
    lines.append("")
    lines.append("roles in base_offsets: r=read w=write m=rmw a=address")
    lines.append("function access counts:")
    for entry in sorted(functions):
        item = functions[entry]
        if not item["ram"] and not item["hardware"] and not item["offsets"]:
            continue
        lines.append(
            "  %s %s insns=%d ram=%d hardware=%d offsets=%d ram_addrs=%s "
            "base_offsets=%s"
            % (
                hex6(entry),
                item["name"],
                item["insns"],
                len(item["ram"]),
                len(item["hardware"]),
                len(item["offsets"]),
                ",".join(hex6(addr) for addr in sorted({row[0] for row in item["ram"]})) or "-",
                format_offsets(item["offsets"]),
            )
        )
    return lines


def write_atomic(path, text):
    tmp = path + ".tmp.%d" % os.getpid()
    with open(tmp, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    os.replace(tmp, path)


def write_outputs(profile, lines, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    json_path = os.path.join(out_dir, "ram_access.json")
    text_path = os.path.join(out_dir, "ram_access.txt")
    write_atomic(json_path, json.dumps(profile, indent=1, sort_keys=True) + "\n")
    write_atomic(text_path, "\n".join(lines) + "\n")
    return json_path, text_path


def add_segments(image, specs):
    for spec in specs:
        fields = spec.split(":")
        if len(fields) not in (2, 3):
            raise SystemExit(
                "--segment needs BASE:FILE[:NAME], got %r" % spec
            )
        base = int(fields[0], 16)
        with open(fields[1], "rb") as handle:
            data = handle.read()
        name = fields[2] if len(fields) == 3 else os.path.basename(fields[1])
        image.add_segment(base, data, name)


def main(argv):
    parser = argparse.ArgumentParser(
        prog="ram_profile.py",
        description="static profile of absolute RAM and hardware accesses",
    )
    parser.add_argument("--rom", default="rom/ristar.md")
    parser.add_argument("--db", default="db")
    parser.add_argument("--segment", action="append", default=[])
    parser.add_argument("--out-dir", default=os.path.join("build", "analysis"))
    parser.add_argument("--top", type=int, default=40)
    args = parser.parse_args(argv)

    image = Image.from_rom(args.rom)
    add_segments(image, args.segment)
    analysis = analyze(image, args.db)
    ram, hardware, functions = build_profile(analysis)
    full_lines = summary_lines(ram, hardware, functions, args.top)
    summary_end = full_lines.index("all ram addresses:")
    summary = full_lines[:summary_end]
    profile = {
        "rom": args.rom,
        "db": args.db,
        "segments": args.segment,
        "summary": {
            "functions": len(functions),
            "instructions": sum(item["insns"] for item in functions.values()),
            "ram_distinct": len(ram),
            "ram_accesses": sum(len(item["ram"]) for item in functions.values()),
            "hardware_distinct": len(hardware),
            "hardware_accesses": sum(
                len(item["hardware"]) for item in functions.values()
            ),
            "functions_without_absolute_ram": sum(
                1 for item in functions.values() if not item["ram"]
            ),
            "functions_without_absolute_access": sum(
                1 for item in functions.values()
                if not item["ram"] and not item["hardware"]
            ),
        },
        "ram": table_to_json(ram),
        "hardware": table_to_json(hardware),
        "functions": {
            hex6(entry): function_to_json(functions[entry])
            for entry in sorted(functions)
        },
    }
    json_path, text_path = write_outputs(profile, full_lines, args.out_dir)
    for line in summary:
        print(line)
    print("wrote %s and %s" % (json_path, text_path))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
