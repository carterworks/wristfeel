#!/usr/bin/env python3
import os
import random
import sys

TOOLS_DIR = os.path.dirname(os.path.abspath(__file__))
if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)

from m68k.decode import decode, format_insn
from m68k.emit import TestFlow, emit_insn, is_supported_op
from m68k.families import (
    FAMILY_NAMES,
    FAMILY_OF,
    a7_required_variant,
    all_instructions,
    load_families,
    shape_of,
)

SEED = 0x68000
MAX_CASE_BYTES = 10


def decode_bytes(data):
    buffer = bytearray(0x1000 + len(data) + 8)
    buffer[0x1000:0x1000 + len(data)] = data
    return decode(buffer, 0x1000)


def c_string(text):
    escaped = text.replace("\\", "\\\\").replace('"', '\\"')
    return f'"{escaped}"'


def case_entries(modules, names):
    entries = []
    for name in names:
        module = modules[name]
        for data in module.cases(random.Random(SEED)):
            if len(data) > MAX_CASE_BYTES:
                raise SystemExit(
                    f"case for {name} is {len(data)} bytes, harness limit is "
                    f"{MAX_CASE_BYTES}"
                )
            entries.append((name, data))
    return entries


def write_cases(path, entries):
    lines = ['#include "difftest.h"', ""]
    formatted = []
    for index, (family, data) in enumerate(entries):
        insn = decode_bytes(data)
        formatted.append((index, family, data, format_insn(insn)))
        lines.append(f"static void case_{index}(struct cpu *c)")
        lines.append("{")
        for line in emit_insn(insn, TestFlow()):
            lines.append("  " + line)
        lines.append("}")
        lines.append("")

    lines.append("const struct difftest_case difftest_cases[] = {")
    for index, family, data, name in formatted:
        values = ", ".join(f"0x{byte:02X}" for byte in data)
        lines.append(
            f"  {{ {c_string(name)}, {c_string(family)}, "
            f"{{ {values} }}, {len(data)}, case_{index} }},"
        )
    lines.append("};")
    lines.append("")
    lines.append(
        "const int difftest_case_count = "
        "(int)(sizeof(difftest_cases) / sizeof(difftest_cases[0]));"
    )
    lines.append("")

    with open(path, "w", encoding="utf-8") as output:
        output.write("\n".join(lines))


def list_families(modules):
    for name in FAMILY_NAMES:
        ops = [op_name for op_name, family in FAMILY_OF.items() if family == name]
        implemented = sum(1 for op_name in ops if is_supported_op(op_name))
        module = modules.get(name)
        cases = sum(1 for _ in module.cases(random.Random(SEED))) if module is not None else 0
        line = f"{name} ops={len(ops)} implemented={implemented} cases={cases}"
        always = _always_traps(module)
        if always:
            line += f" always_trap={len(always)} ops"
        print(line)
    valid = 0
    supported = 0
    for _, insn in all_instructions():
        valid += 1
        if is_supported_op(insn.op):
            supported += 1
    print(f"opcodes: supported={supported} of valid={valid}")


def _always_traps(module):
    if module is None:
        return ()
    return tuple(getattr(module, "ALWAYS_TRAPS", ()))


def _shape_text(shape):
    op_name, size, src_mode, dst_mode = shape
    return f"{op_name} size={size} src={src_mode} dst={dst_mode}"


def audit_families(modules):
    failed = False
    for name in FAMILY_NAMES:
        module = modules.get(name)
        if module is None:
            continue
        always = frozenset(_always_traps(module))
        shapes = {}
        for _, insn in all_instructions():
            if FAMILY_OF.get(insn.op) != name:
                continue
            if insn.op in always or not is_supported_op(insn.op):
                continue
            variants = shapes.setdefault(shape_of(insn), set())
            variant = a7_required_variant(insn)
            if variant is not None:
                variants.add(variant)
        covered = set()
        covered_variants = {}
        for data in module.cases(random.Random(SEED)):
            insn = decode_bytes(data)
            if FAMILY_OF.get(insn.op) != name:
                continue
            if insn.op in always:
                print(f"  unexpected always-trap case: {_shape_text(shape_of(insn))}")
                failed = True
                continue
            shape = shape_of(insn)
            covered.add(shape)
            variant = a7_required_variant(insn)
            if variant is not None:
                covered_variants.setdefault(shape, set()).add(variant)
        missing = sorted(set(shapes) - covered)
        a7_missing = sorted(
            (shape, variant)
            for shape, variants in shapes.items()
            if shape in covered
            for variant in variants - covered_variants.get(shape, set())
        )
        line = (
            f"family {name}: shapes={len(shapes)} "
            f"covered={len(shapes) - len(missing)} missing={len(missing)} "
            f"a7_variants_missing={len(a7_missing)}"
        )
        if always:
            line += f" always_trap={len(always)} ops"
        print(line)
        for shape in missing:
            print(f"  missing: {_shape_text(shape)}")
        for shape, variant in a7_missing:
            print(f"  missing a7 {variant}: {_shape_text(shape)}")
        if missing or a7_missing:
            failed = True
    return 1 if failed else 0


def main(argv):
    if len(argv) == 2 and argv[1] == "--list":
        list_families(load_families())
        return 0
    if len(argv) == 2 and argv[1] == "--audit":
        return audit_families(load_families())
    if len(argv) != 3:
        print(
            "usage: difftest_gen.py FAMILY OUT.c | difftest_gen.py --list | "
            "difftest_gen.py --audit",
            file=sys.stderr,
        )
        return 2
    family, path = argv[1], argv[2]
    modules = load_families()
    if family == "all":
        names = [name for name in FAMILY_NAMES if name in modules]
    elif family in modules:
        names = [family]
    else:
        implemented = ", ".join(name for name in FAMILY_NAMES if name in modules)
        print(
            f"difftest_gen: family {family!r} is not implemented "
            f"(implemented: {implemented})",
            file=sys.stderr,
        )
        return 1
    entries = case_entries(modules, names)
    if not entries:
        print(f"difftest_gen: family {family!r} produced no cases", file=sys.stderr)
        return 1
    write_cases(path, entries)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
