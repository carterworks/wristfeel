#!/usr/bin/env python3
"""check-z80: decoder table, real image analysis, generation and unit programs."""

import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ROM = os.path.join(ROOT, "rom", "ristar.md")
TOOLS = os.path.join(ROOT, "tools")
DB = os.path.join(ROOT, "db", "z80")
BUILD = os.path.join(ROOT, "build", "z80")
GEN = os.path.join(ROOT, "build", "gen", "z80")
TESTS = os.path.join(ROOT, "tests", "z80")
CLANG = os.environ.get("CC", "clang")
CFLAGS = ["-std=c11", "-Wall", "-Wextra", "-Werror", "-O2",
          "-I" + os.path.join(ROOT, "src", "platform"), "-I" + TESTS]

sys.path.insert(0, TOOLS)
sys.path.insert(0, TESTS)

from z80.analysis import analyze  # noqa: E402
from z80.decode import Unsupported, decode  # noqa: E402
from z80.program import program_lines  # noqa: E402
import decode_cases  # noqa: E402
import fixes  # noqa: E402
import programs as program_table  # noqa: E402

CHECK_FIELDS = [
    "a", "f", "b", "c", "d", "e", "h", "l",
    "a2", "f2", "b2", "c2", "d2", "e2", "h2", "l2",
    "ix", "iy", "sp", "wz", "i", "iff1", "iff2", "im", "halted", "irq",
    "nmi", "cycles", "pc",
]


def fail(reason):
    print("FAIL: check-z80 %s" % reason)
    return 1


def run(args, **kwargs):
    result = subprocess.run(args, cwd=ROOT, capture_output=True, text=True,
                            **kwargs)
    return result


def check_decode():
    failures = 0
    for text, length, cost, mnemonic in decode_cases.CASES:
        data = bytes.fromhex(text) + bytes(4)
        try:
            insn = decode(data, 0)
        except Exception as error:
            print("FAIL decode %s: %s" % (text, error))
            failures += 1
            continue
        if (insn.length, insn.cost, insn.text) != (length, cost, mnemonic):
            print("FAIL decode %s: got (%d, %d, %r), want (%d, %d, %r)"
                  % (text, insn.length, insn.cost, insn.text, length, cost,
                     mnemonic))
            failures += 1
    for text in decode_cases.UNSUPPORTED:
        data = bytes.fromhex(text) + bytes(4)
        try:
            insn = decode(data, 0)
        except Unsupported:
            continue
        except Exception as error:
            print("FAIL decode %s: wrong error %s" % (text, error))
            failures += 1
            continue
        print("FAIL decode %s: accepted as %r" % (text, insn.text))
        failures += 1
    if failures:
        return None
    return len(decode_cases.CASES)


def read_image():
    with open(os.path.join(DB, "image.txt"), "r", encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            fields = line.split()
            source = int(fields[0], 16)
            base = int(fields[1], 16)
            size = int(fields[2], 16)
            return source, base, size
    raise SystemExit("db/z80/image.txt has no image line")


def read_entries():
    entries = []
    with open(os.path.join(DB, "entries.txt"), "r", encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            entries.append(int(line.split()[0], 16))
    return entries


def read_indirect():
    listed = set()
    path = os.path.join(DB, "indirect.txt")
    with open(path, "r", encoding="utf-8") as handle:
        for number, line in enumerate(handle, 1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            fields = line.split()
            if len(fields) != 3:
                raise SystemExit("%s:%d: expected KIND SITE TARGET"
                                 % (path, number))
            listed.add((fields[0], int(fields[1], 16), int(fields[2], 16)))
    return listed


def check_loader(source, base, size):
    from m68k.decode import decode as m68k_decode
    with open(ROM, "rb") as handle:
        rom = handle.read()
    wanted = [
        (0x0C97B8, "lea", 0x0CC599),
        (0x0C97BE, "lea", 0x00A00000),
        (0x0C97C4, "move", 0x02DB),
        (0x0C97CE, "lea", 0x0CC875),
        (0x0C97D4, "lea", 0x00A002DC),
        (0x0C97DA, "move", 0x137E),
    ]
    for addr, op, value in wanted:
        insn = m68k_decode(rom, addr)
        if insn.op != op or insn.src.value != value:
            return "loader at %06X is %s %s, want %s 0x%X" % (
                addr, insn.op, insn.src, op, value)
    if 0x02DB + 1 != 0x02DC or 0x137E + 1 != 0x137F:
        return "loader counts do not add up"
    if 0x0CC599 + 0x02DC != 0x0CC875:
        return "the two loader sources are not adjacent"
    if 0x02DC + 0x137F != size:
        return "loader sizes do not sum to the image size"
    if source != 0x0CC599 or base != 0x0000:
        return "db/z80/image.txt does not match the loader"
    return None


def check_analysis(image, base, entries):
    analysis = analyze(image, base, entries)
    if analysis.unreached:
        return None, "code range has %d unreached bytes" % len(analysis.unreached)
    if analysis.code_bytes + analysis.data_bytes != len(image):
        return None, "code and data bytes do not add up"
    listed = read_indirect()
    for site, kind, target in analysis.indirect:
        if target is None:
            return None, "unresolved %s at %04X" % (kind, site)
        if (kind[0], site, target) not in listed:
            return None, ("%s at %04X -> %04X is not in db/z80/indirect.txt"
                          % (kind, site, target))
    return analysis, None


def collect_program(chunks):
    size = max(start + len(data) for start, data in chunks.items())
    image = bytearray(size)
    for start, data in chunks.items():
        image[start:start + len(data)] = data
    insns = {}
    work = sorted(chunks)
    while work:
        addr = work.pop()
        if addr in insns:
            continue
        try:
            insn = decode(bytes(image), addr)
        except Exception as error:
            raise SystemExit("program decode at %04X: %s" % (addr, error))
        insns[addr] = insn
        next_addr = insn.next_addr
        targets = []
        if insn.op in ("jp", "jr", "djnz"):
            if insn.dst.startswith("("):
                targets = []
            elif insn.cond is None and insn.op != "djnz":
                targets = [insn.target]
            else:
                targets = [insn.target, next_addr]
        elif insn.op == "call":
            targets = [insn.target, next_addr]
        elif insn.op == "ret":
            targets = [next_addr] if insn.cond else []
        elif insn.op in ("reti", "retn"):
            targets = []
        elif insn.op == "rst":
            targets = [insn.target, next_addr]
        elif insn.op == "halt":
            targets = []
        else:
            targets = [next_addr]
        for target in targets:
            if target >= size:
                raise SystemExit("program target %04X is outside the image"
                                 % target)
            work.append(target)
    for addr, insn in insns.items():
        for other in insns:
            if addr < other < addr + insn.length:
                raise SystemExit("program instructions overlap at %04X/%04X"
                                 % (addr, other))
    return bytes(image), insns


def generate_programs():
    lines = ["/* generated by tests/z80/check.py; do not edit */",
             "#include <stdio.h>", "#include <string.h>", '#include "harness.h"', ""]
    entries = []
    for case in program_table.PROGRAMS:
        name = case["name"]
        chunks = {int(start): bytes.fromhex(text)
                  for start, text in case["chunks"].items()}
        image, insns = collect_program(chunks)
        at = min(chunks)
        lines.append("static const uint8_t code_%s[%d] = {" % (name, len(image)))
        for offset in range(0, len(image), 16):
            chunk = image[offset:offset + 16]
            lines.append("  " + "".join("0x%02X, " % b for b in chunk).rstrip())
        lines.append("};")
        lines.append("")
        lines.extend(program_lines(insns, set(), "run_%s" % name))
        lines.append("")
        lines.append("static void setup_%s(struct z80 *z, uint8_t *ram)" % name)
        lines.append("{")
        lines.append("  memcpy(ram + 0x%04X, code_%s, sizeof code_%s);"
                     % (at, name, name))
        for field in CHECK_FIELDS:
            if field in ("cycles", "pc"):
                continue
            value = case["init"].get(field, program_table.DEFAULTS[field])
            lines.append("  z->%s = 0x%X;" % (field, value))
        lines.append("  z->pc = 0x%04X;" % at)
        for addr, value in sorted(case["ram"].items()):
            lines.append("  ram[0x%04X] = 0x%02X;" % (addr, value))
        lines.append("}")
        lines.append("")
        lines.append("static const char *check_%s(const struct z80 *z, "
                     "const uint8_t *ram)" % name)
        lines.append("{")
        lines.append("  (void)ram;")
        expect = case["expect"]
        for field in CHECK_FIELDS:
            if field == "r" and "r" not in expect:
                continue
            if field == "wz" and "wz" not in expect:
                continue
            if field in ("cycles", "pc"):
                value = expect[field]
            else:
                value = expect.get(field, case["init"].get(
                    field, program_table.DEFAULTS[field]))
            lines.append('  if (z->%s != 0x%X) { printf("  got %s=0x%%llX\\n", '
                         '(unsigned long long)z->%s); return "%s"; }'
                         % (field, value, field, field, field))
        for addr, value in sorted(case["expect_ram"].items()):
            lines.append('  if (ram[0x%04X] != 0x%02X) return "ram[0x%04X]";'
                         % (addr, value, addr))
        if "out_port" in expect:
            lines.append('  if (z80_test_out_port != 0x%04X) return "out_port";'
                         % expect["out_port"])
            lines.append('  if (z80_test_out_value != 0x%02X) return '
                         '"out_value";' % expect["out_value"])
        lines.append("  return NULL;")
        lines.append("}")
        lines.append("")
        entries.append('  { "%s", run_%s, setup_%s, check_%s, %d, %d },'
                       % (name, name, name, name, expect["cycles"],
                          1 if case["resume"] else 0))
    lines.append("const struct z80_case z80_cases[] = {")
    lines.extend(entries)
    lines.append("};")
    lines.append("const unsigned z80_case_count = "
                 "sizeof z80_cases / sizeof z80_cases[0];")
    lines.append("")
    path = os.path.join(BUILD, "tests", "programs.c")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines))
    return path


def compile_object(source, target):
    result = run([CLANG] + CFLAGS + ["-c", source, "-o", target])
    if result.returncode != 0:
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        return False
    return True


def main():
    os.makedirs(BUILD, exist_ok=True)
    os.makedirs(GEN, exist_ok=True)

    decoded = check_decode()
    if decoded is None:
        return 1

    if fixes.run() != 0:
        return fail("decoder/operand fix checks failed")

    source, base, size = read_image()
    error = check_loader(source, base, size)
    if error is not None:
        return fail(error)

    with open(ROM, "rb") as handle:
        rom = handle.read()
    image = rom[source:source + size]
    entries = read_entries()
    analysis, error = check_analysis(image, base, entries)
    if error is not None:
        return fail(error)

    result = run([sys.executable, os.path.join(TOOLS, "z80", "translate.py"),
                  "--rom", ROM, "--db", DB, "--out", BUILD, "--gen", GEN,
                  "--quiet"])
    if result.returncode != 0:
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        return fail("translation failed")
    counts = dict(re.findall(r"(\w+)=(\d+)", result.stdout))
    if counts.get("instructions") != str(analysis.instructions):
        return fail("translator and check disagree on the instruction count")

    driver_c = os.path.join(GEN, "z80_driver.c")
    if not compile_object(driver_c, os.path.join(BUILD, "z80_driver.o")):
        return fail("generated driver does not compile")

    coverage_c = os.path.join(BUILD, "coverage.c")
    result = run([sys.executable, os.path.join(TOOLS, "z80", "translate.py"),
                  "--coverage", "--out", coverage_c])
    if result.returncode != 0:
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        return fail("coverage generation failed")
    match = re.search(r"total=(\d+)", result.stdout)
    if match is None or match.group(1) != "716":
        return fail("coverage count is not 716 documented encodings: %s"
                    % result.stdout.strip())
    wanted = {"main": "252", "cb": "248", "ed": "76", "dd": "39",
              "fd": "39", "ddcb": "31", "fdcb": "31"}
    found = dict(re.findall(r"(\w+)=(\d+)", result.stdout))
    for group, count in wanted.items():
        if found.get(group) != count:
            return fail("coverage %s=%s, want %s" % (group, found.get(group),
                                                     count))
    if not compile_object(coverage_c, os.path.join(BUILD, "coverage.o")):
        return fail("coverage file does not compile")

    one_c = os.path.join(BUILD, "one_example.c")
    result = run([sys.executable, os.path.join(TOOLS, "z80", "translate.py"),
                  "--one", "36 12", "--at", "1000", "--name",
                  "z80_one_example", "--out", one_c])
    if result.returncode != 0:
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        return fail("--one generation failed")
    with open(one_c, "r", encoding="utf-8") as handle:
        one_text = handle.read()
    if "void z80_one_example(struct z80 *z)" not in one_text:
        return fail("--one did not emit the documented signature")
    if not compile_object(one_c, os.path.join(BUILD, "one_example.o")):
        return fail("--one file does not compile")
    one_binary = os.path.join(BUILD, "test_one")
    result = run([CLANG] + CFLAGS + [
        "-o", one_binary, os.path.join(TESTS, "test_one.c"),
        os.path.join(ROOT, "src", "platform", "z80_rt.c"), one_c])
    if result.returncode != 0:
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        return fail("one-instruction harness does not compile")
    result = run([one_binary])
    if result.returncode != 0 or "ok one-example" not in result.stdout:
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        return fail("one-instruction harness failed")

    programs_c = generate_programs()
    binary = os.path.join(BUILD, "test_z80")
    result = run([CLANG] + CFLAGS + [
        "-o", binary,
        os.path.join(TESTS, "test_z80.c"),
        os.path.join(ROOT, "src", "platform", "z80_rt.c"),
        driver_c, programs_c])
    if result.returncode != 0:
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        return fail("test harness does not compile")

    result = run([binary])
    sys.stdout.write(result.stdout)
    sys.stderr.write(result.stderr)
    if result.returncode != 0:
        return fail("unit programs failed")
    match = re.search(r"cases=(\d+) failed=0", result.stdout)
    if match is None:
        return fail("unit program summary missing")
    case_count = int(match.group(1))

    result = run([binary, "--resume"])
    sys.stdout.write(result.stdout)
    sys.stderr.write(result.stderr)
    if result.returncode != 0:
        return fail("resume test failed")
    resume = re.search(r"boundaries=(\d+) splits=(\d+)", result.stdout)
    if resume is None:
        return fail("resume summary missing")

    for mode, needle in (("--guard-code", "write into translated code at 0000"),
                         ("--guard-mismatch", "image mismatch at 0100")):
        result = run([binary, mode])
        if result.returncode != 3 or "TRAP z80" not in result.stderr or \
                needle not in result.stderr:
            sys.stdout.write(result.stdout)
            sys.stderr.write(result.stderr)
            return fail("%s did not trap as expected" % mode)
    for mode in ("--guard-operand", "--guard-data", "--driver-smoke",
                 "--driver-run"):
        result = run([binary, mode])
        if result.returncode != 0 or not result.stdout.startswith("ok "):
            sys.stdout.write(result.stdout)
            sys.stderr.write(result.stderr)
            return fail("%s failed" % mode)

    print("PASS: check-z80 decode=%d programs=%d coverage=716 "
          "instructions=%d code=%d data=%d selfmod=%d resume=%s"
          % (decoded, case_count, analysis.instructions, analysis.code_bytes,
             analysis.data_bytes, len(analysis.code_writes),
             resume.group(1)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
