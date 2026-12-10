#!/usr/bin/env python3
"""Instruction-level tests of the whole-program translator.

Each test is a tiny hand-assembled 68000 program.  It is translated by the
real pipeline (tools/translate.py), compiled together with the real runtime
(src/platform/m68k_rt.c and bus.c) and executed natively; the expected
registers, memory and process behaviour are written in the test body.
"""

import glob
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TOOLS = os.path.join(ROOT, "tools")
BUILD = os.path.join(ROOT, "build", "tests", "translate",
                     "run-%d" % os.getpid())
sys.path.insert(0, TOOLS)

import translate as translator
from m68k import emit as emit_module
from m68k.decode import decode
from m68k.program import ProgramFlow, ProgramStats

CFLAGS = [
    "-O1", "-g", "-std=c11", "-Wall",
    "-Wno-unused-label", "-Wno-unused-variable",
    "-Wno-unused-but-set-variable", "-Wno-unused-parameter",
]
CFLAGS_O0 = [flag if flag != "-O1" else "-O0" for flag in CFLAGS]
SENTINEL = 0x00EEEEEE
STACK = 0x00FFF000


def words(*values):
    return b"".join(word.to_bytes(2, "big") for word in values)


def longs(*values):
    return b"".join((value & 0xFFFFFFFF).to_bytes(4, "big") for value in values)


def moveq(value, reg):
    return words(0x7000 | (reg << 9) | (value & 0xFF))


def move_l(src, dst):
    return words(0x2000 | (dst << 9) | src)


def movea_l(address, reg):
    return words(0x2079 | reg) + longs(address)


def movea_imm_l(address, reg):
    return words(0x207C | reg) + longs(address)


def addi_l(value, reg):
    return words(0x0680 | reg) + longs(value)


def subi_l(value, reg):
    return words(0x0480 | reg) + longs(value)


def addq_l(value, reg, areg=False):
    return words(
        0x5000 | ((value & 7) << 9) | (0x02 << 6) | ((1 if areg else 0) << 3) | reg
    )


def subq_l(value, reg, areg=False):
    return words(
        0x5100 | ((value & 7) << 9) | (0x02 << 6) | ((1 if areg else 0) << 3) | reg
    )


def tst_l(reg):
    return words(0x4A80 | reg)


def branch(opcode, addr, target):
    displacement = target - (addr + 2)
    if -128 <= displacement <= 127:
        return words(opcode | (displacement & 0xFF))
    return words(opcode, displacement & 0xFFFF)


def dbf(reg, addr, target):
    return words(0x51C8 | reg, (target - (addr + 2)) & 0xFFFF)


def pea_l(address):
    return words(0x4879) + longs(address)


def jsr_abs(address):
    return words(0x4EB9) + longs(address)


def bsr(addr, target):
    return branch(0x6100, addr, target)


def move_l_to_sp(value):
    return words(0x2EBC) + longs(value)


def move_l_to_disp_sp(value, disp):
    return words(0x2F7C) + longs(value) + words(disp)


def move_l_to_abs(value, address):
    return words(0x23FC) + longs(value) + longs(address)


def move_b_to_abs(value, address):
    return words(0x13FC, value) + longs(address)


def movea_l_imm_to(address, reg):
    return words(0x207C | (reg << 9)) + longs(address)


def movea_l_abs_to(address, reg):
    return words(0x2079 | (reg << 9)) + longs(address)


def move_w_sp_to_abs(address):
    return words(0x33D7) + longs(address)


def move_l_disp_sp_to_abs(disp, address):
    return words(0x23EF, disp) + longs(address)


def move_w_abs_to_sr(address):
    return words(0x46F9) + longs(address)


def move_w_imm_to_sr(value):
    return words(0x46FC, value)


def addq_l_abs(value, address):
    return words(0x52B9) + longs(address)


def cmpi_l_abs(value, address):
    return words(0x0CB9) + longs(value) + longs(address)


def tst_b_abs(address):
    return words(0x4A39) + longs(address)


RTS = words(0x4E75)
NOP = words(0x4E71)
JMP_A0 = words(0x4ED0)
JSR_A0 = words(0x4E90)


class Rom:
    def __init__(self, reset=0x200, size=0x1000):
        self.data = bytearray(b"\x4E\x71" * (size // 2))
        self.data[0:4] = longs(0xFFFE00)
        self.data[4:8] = longs(reset)
        for offset in range(8, 0x100, 4):
            self.data[offset:offset + 4] = longs(0x100)
        self.data[0x100:0x102] = words(0x4E73)

    def put(self, addr, data):
        self.data[addr:addr + len(data)] = data
        return addr + len(data)

    def bytes(self):
        return bytes(self.data)


PRELUDE = r"""
#include "gen.h"
#include "m68k.h"
#include "bus.h"
#include "m68k_hand.h"
#include <stdio.h>
#include <string.h>

#define SENTINEL 0x%08Xu
#define STACK 0x%08Xu

static int failures;

static int check(uint32_t got, uint32_t want, const char *what)
{
  if (got == want) return 0;
  printf("  %%s: got %%08X want %%08X\n", what, got, want);
  return 1;
}

static int check_le(uintptr_t got, uintptr_t limit, const char *what)
{
  if (got <= limit) return 0;
  printf("  %%s: got %%lu want <= %%lu\n", what, (unsigned long)got,
         (unsigned long)limit);
  return 1;
}

static void cpu_start(uint32_t entry)
{
  memset(&g_cpu, 0, sizeof g_cpu);
  g_cpu.a[7] = STACK;
  g_cpu.pc = entry;
  g_cpu.imask = 7;
  g_cpu.s = 1;
  g_cpu.cycle_end = (int64_t)1 << 60;
  g_cpu.refresh_deadline = (int64_t)1 << 60;
}

static void push32(uint32_t value)
{
  g_cpu.a[7] -= 4;
  wr32(g_cpu.a[7], value);
}

static int64_t io_seen_cycles;
static int64_t io_read_at[8];
static int io_reads;
static int64_t io_write_at[16];
static int io_writes;
static int ack_count;
static int64_t ack_at[8];
static int ack_levels[8];
static int ack_next[8];

static uintptr_t depth_base;
static uintptr_t ack_depth_at[16];
static uintptr_t ack_depth_max;
static int trigger_irq_level;
static uint32_t trigger_irq_addr;

uint8_t io_read8(uint32_t addr) { (void)addr; return 0xFF; }
uint16_t io_read16(uint32_t addr)
{
  io_seen_cycles = g_cpu.cycles;
  if (io_reads < 8) io_read_at[io_reads] = g_cpu.cycles;
  io_reads++;
  (void)addr;
  return 0xFFFF;
}
void io_write8(uint32_t addr, uint8_t value)
{
  (void)value;
  if (trigger_irq_level && addr == trigger_irq_addr) {
    g_cpu.irq = (uint8_t)trigger_irq_level;
    g_cpu.cycle_end = g_cpu.cycles;
  }
}
void io_write16(uint32_t addr, uint16_t value)
{
  if (io_writes < 16) io_write_at[io_writes] = g_cpu.cycles;
  io_writes++;
  (void)addr;
  (void)value;
}
void hw_sync(struct cpu *c) { (void)c; }
void hw_irq_ack(struct cpu *c, int level)
{
  int index = ack_count;
  ack_count++;
  if (index < 8) {
    ack_at[index] = g_cpu.cycles;
    ack_levels[index] = level;
    c->irq = (uint8_t)ack_next[index];
  } else {
    c->irq = 0;
  }
  if (depth_base) {
    uintptr_t depth = depth_base - (uintptr_t)&index;
    if (index < 16) ack_depth_at[index] = depth;
    if (depth > ack_depth_max) ack_depth_max = depth;
  }
}
""" % (SENTINEL, STACK)


def main_source(body):
    return PRELUDE + "\n" + body + "\n"


class Case:
    def __init__(self, name, rom, entries=(), edges=(), replacements=None,
                 segments=(), main="", expect_exit=0, expect_stderr=(),
                 args=(), source_checks=(), cflags=None, unsupported_op=None):
        self.name = name
        self.rom = rom
        self.entries = list(entries)
        self.edges = list(edges)
        self.replacements = replacements
        self.segments = list(segments)
        self.main = main
        self.expect_exit = expect_exit
        self.expect_stderr = expect_stderr
        self.args = args
        self.source_checks = source_checks
        self.cflags = cflags
        self.unsupported_op = unsupported_op


def call_checks(entry, checks):
    lines = [
        "int main(void)",
        "{",
        "  cpu_start(0x%06Xu);" % entry,
        "  push32(SENTINEL);",
        "  fn_%06X(&g_cpu);" % entry,
    ]
    lines.extend("  " + check for check in checks)
    lines.extend([
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return "\n".join(lines)


def write_case_files(case, directory):
    os.makedirs(directory, exist_ok=True)
    for name in os.listdir(directory):
        path = os.path.join(directory, name)
        shutil.rmtree(path) if os.path.isdir(path) else os.remove(path)
    rom_path = os.path.join(directory, "rom.bin")
    with open(rom_path, "wb") as handle:
        handle.write(case.rom)
    db_path = os.path.join(directory, "db")
    os.makedirs(db_path)
    with open(os.path.join(db_path, "entries.txt"), "w", encoding="utf-8") as handle:
        for addr, note in case.entries:
            handle.write("%06X %s\n" % (addr, note))
    with open(os.path.join(db_path, "indirect.txt"), "w", encoding="utf-8") as handle:
        for kind, source, target in case.edges:
            handle.write("%s %06X %06X\n" % (kind, source, target))
    with open(os.path.join(db_path, "names.json"), "w", encoding="utf-8") as handle:
        handle.write('{"functions": {}, "ram": {}}\n')
    replacements_path = None
    if case.replacements is not None:
        ranges = [(0, len(case.rom))]
        for spec in case.segments:
            ranges.append((spec[0], spec[0] + len(spec[1])))
        replacements_path = os.path.join(directory, "replacements.txt")
        with open(replacements_path, "w", encoding="utf-8") as handle:
            for addr, symbol in case.replacements.items():
                inside = any(start <= addr < end for start, end in ranges)
                handle.write(
                    "%06X %s sync=\n" % (addr, symbol)
                    if inside
                    else "%06X %s\n" % (addr, symbol)
                )
    segment_specs = []
    for index, spec in enumerate(case.segments):
        base, data, name = spec[0], spec[1], spec[2]
        segment_path = os.path.join(directory, "segment%d.bin" % index)
        with open(segment_path, "wb") as handle:
            handle.write(data)
        text = "%06X:%s:%s" % (base, segment_path, name)
        if len(spec) > 3:
            text += ":%s" % spec[3]
        segment_specs.append(text)
    with open(os.path.join(directory, "test_main.c"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write(main_source(case.main))
    return rom_path, db_path, replacements_path, segment_specs


def compile_case(case, directory):
    rom_path, db_path, replacements_path, segment_specs = write_case_files(
        case, directory
    )
    out_dir = os.path.join(directory, "gen")
    argv = ["--rom", rom_path, "--db", db_path, "--out", out_dir, "--quiet"]
    for spec in segment_specs:
        argv.extend(["--segment", spec])
    if replacements_path is not None:
        argv.extend(["--replacements", replacements_path])
    removed = None
    if case.unsupported_op is not None:
        removed = emit_module._EMITTERS.pop(case.unsupported_op, None)
    try:
        translated = translator.main(argv)
    finally:
        if removed is not None:
            emit_module._EMITTERS[case.unsupported_op] = removed
    if translated != 0:
        return None, "translation failed"
    sources = sorted(glob.glob(os.path.join(out_dir, "gen_*.c")))
    sources = [path for path in sources if not path.endswith("gen_cycles.c")]
    sources.append(os.path.join(directory, "test_main.c"))
    sources.extend([
        os.path.join(ROOT, "src", "platform", "m68k_rt.c"),
        os.path.join(ROOT, "src", "platform", "bus.c"),
    ])
    binary = os.path.join(directory, "test")
    flags = CFLAGS if case.cflags is None else case.cflags
    command = [
        "clang", *flags,
        "-I" + os.path.join(ROOT, "src", "platform"),
        "-I" + out_dir,
        "-o", binary,
        *sources,
    ]
    built = subprocess.run(command, capture_output=True, text=True)
    if built.returncode != 0:
        return None, "compile failed:\n" + built.stderr.strip()
    return binary, None


def run_binary(binary, directory, args, expect_exit, expect_stderr):
    environment = dict(os.environ)
    environment["RISTAR_UNKNOWN_LOG"] = os.path.join(directory, "unknown.txt")
    run = subprocess.run([binary, *args], capture_output=True, text=True,
                         cwd=directory, env=environment)
    if run.returncode != expect_exit:
        return "exit %d, expected %d\nstdout: %s\nstderr: %s" % (
            run.returncode, expect_exit, run.stdout.strip(),
            run.stderr.strip(),
        )
    for text in expect_stderr:
        if text not in run.stderr:
            return "stderr does not contain %r:\n%s" % (text, run.stderr.strip())
    if expect_exit == 0 and run.stdout.strip():
        return "failure output:\n%s" % run.stdout.strip()
    return None


def straight_line():
    rom = Rom()
    end = rom.put(0x200, moveq(10, 0))
    end = rom.put(end, addi_l(0x1111, 0))
    end = rom.put(end, subi_l(0x21, 0))
    end = rom.put(end, move_l(0, 2))
    rom.put(end, RTS)
    main = call_checks(0x200, [
        "failures += check(g_cpu.d[0], 0x000010FAu, \"d0\");",
        "failures += check(g_cpu.d[2], 0x000010FAu, \"d2\");",
        "failures += check((uint32_t)(g_cpu.cycles + g_cpu.pending), 56u * 7u, \"cycles\");",
    ])
    return Case("straight-line arithmetic", rom.bytes(), main=main)


def dbf_loop():
    rom = Rom()
    rom.put(0x200, moveq(0, 0))
    rom.put(0x202, moveq(3, 1))
    rom.put(0x204, addq_l(1, 0))
    rom.put(0x206, dbf(1, 0x206, 0x204))
    rom.put(0x20A, RTS)
    main = call_checks(0x200, [
        "failures += check(g_cpu.d[0], 4u, \"d0\");",
        "failures += check(g_cpu.d[1], 0x0000FFFFu, \"d1\");",
        "failures += check((uint32_t)(g_cpu.cycles + g_cpu.pending), 100u * 7u, \"cycles\");",
    ])
    return Case("dbf loop", rom.bytes(), main=main)


def bsr_rts():
    rom = Rom()
    rom.put(0x200, branch(0x6100, 0x200, 0x210))
    rom.put(0x202, move_l(0, 2))
    rom.put(0x204, RTS)
    rom.put(0x210, moveq(7, 0))
    rom.put(0x212, RTS)
    main = call_checks(0x200, [
        "failures += check(g_cpu.d[0], 7u, \"d0\");",
        "failures += check(g_cpu.d[2], 7u, \"d2\");",
        "failures += check((uint32_t)(g_cpu.cycles + g_cpu.pending), 58u * 7u, \"cycles\");",
    ])
    return Case("bsr and rts", rom.bytes(), main=main)


def conditional_branch():
    rom = Rom()
    rom.put(0x200, tst_l(1))
    rom.put(0x202, branch(0x6700, 0x202, 0x20A))
    rom.put(0x204, moveq(0x22, 0))
    rom.put(0x206, branch(0x6000, 0x206, 0x20C))
    rom.put(0x208, NOP)
    rom.put(0x20A, moveq(0x11, 0))
    rom.put(0x20C, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.d[1] = 0;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0x11u, \"zero path d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"zero path pc\");",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.d[1] = 5;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0x22u, \"nonzero path d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"nonzero path pc\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("conditional branch both ways", rom.bytes(), main=main)


def conditional_tail():
    rom = Rom()
    rom.put(0x200, branch(0x6700, 0x200, 0x204))
    rom.put(0x202, moveq(0xAA, 0))
    rom.put(0x204, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.z = 1;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0u, \"taken d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"taken pc\");",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.z = 0;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0xFFFFFFAAu, \"not taken d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"not taken pc\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("conditional branch next to a tail call", rom.bytes(),
                entries=[(0x202, "fallthrough entry")], main=main)


def tail_call():
    rom = Rom()
    rom.put(0x200, moveq(0x33, 0))
    rom.put(0x202, branch(0x6000, 0x202, 0x300))
    rom.put(0x300, moveq(0x44, 1))
    rom.put(0x302, RTS)
    main = call_checks(0x200, [
        "failures += check(g_cpu.d[0], 0x33u, \"d0\");",
        "failures += check(g_cpu.d[1], 0x44u, \"d1\");",
    ])
    return Case("tail call by bra", rom.bytes(), entries=[(0x300, "tail")],
                main=main)


def fallthrough_entry():
    rom = Rom()
    rom.put(0x200, moveq(0x55, 0))
    rom.put(0x202, moveq(0x66, 1))
    rom.put(0x204, RTS)
    main = call_checks(0x200, [
        "failures += check(g_cpu.d[0], 0x55u, \"d0\");",
        "failures += check(g_cpu.d[1], 0x66u, \"d1\");",
    ])
    return Case("fall-through into an entry", rom.bytes(),
                entries=[(0x202, "fallthrough")], main=main)


def indirect_jmp():
    rom = Rom()
    rom.put(0x200, movea_l(0xE00100, 0))
    rom.put(0x206, JMP_A0)
    rom.put(0x300, moveq(0x77, 0))
    rom.put(0x302, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  memset(ram, 0, sizeof ram);",
        "  wr32(0xE00100u, 0x00000300u);",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0x77u, \"d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("indirect jmp through a table", rom.bytes(),
                entries=[(0x300, "table target")],
                edges=[("j", 0x206, 0x300)], main=main)


def indirect_jsr():
    rom = Rom()
    rom.put(0x200, JSR_A0)
    rom.put(0x202, move_l(0, 2))
    rom.put(0x204, RTS)
    rom.put(0x400, moveq(0x12, 0))
    rom.put(0x402, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.a[0] = 0x00000400u;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0x12u, \"d0\");",
        "  failures += check(g_cpu.d[2], 0x12u, \"d2\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("indirect jsr through a0", rom.bytes(),
                edges=[("c", 0x200, 0x400)], main=main)


def drop_return():
    rom = Rom()
    rom.put(0x200, branch(0x6100, 0x200, 0x300))
    rom.put(0x204, moveq(0x99, 0))
    rom.put(0x206, RTS)
    rom.put(0x300, addq_l(4, 7, areg=True))
    rom.put(0x302, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0u, \"d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("callee drops its return address", rom.bytes(), main=main)


def replace_slot_unwinds():
    rom = Rom()
    rom.put(0x200, jsr_abs(0x300))
    rom.put(0x206, moveq(1, 1))
    rom.put(0x208, RTS)
    rom.put(0x300, move_l_to_sp(0x400))
    rom.put(0x306, RTS)
    rom.put(0x400, moveq(2, 2))
    rom.put(0x402, RTS)
    main = "\n".join([
        "static uintptr_t depth_base;",
        "static uintptr_t depth_400;",
        "static int probe_calls;",
        "",
        "void probe_400(struct cpu *c)",
        "{",
        "  probe_calls++;",
        "  depth_400 = depth_base - (uintptr_t)__builtin_frame_address(0);",
        "  c->d[2] = 2;",
        "  m68k_rts(c);",
        "}",
        "",
        "int main(void)",
        "{",
        "  char marker;",
        "  depth_base = (uintptr_t)&marker;",
        "  cpu_start(0x000400u);",
        "  push32(SENTINEL);",
        "  m68k_resume(&g_cpu);",
        "  uintptr_t direct = depth_400;",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  probe_calls = 0;",
        "  fn_000200(&g_cpu);",
        "  while ((g_cpu.pc & 0xFFFFFFu) != (SENTINEL & 0xFFFFFFu)) {",
        "    if (!m68k_resume(&g_cpu)) break;",
        "  }",
        "  failures += check(g_cpu.d[0], 0u, \"d0\");",
        "  failures += check(g_cpu.d[1], 0u, \"d1 (continuation skipped)\");",
        "  failures += check(g_cpu.d[2], 2u, \"d2\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  failures += check((uint32_t)probe_calls, 1u, \"probe calls\");",
        "  failures += check_le(depth_400, direct, \"probe depth one frame\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("replace slot unwinds", rom.bytes(),
                entries=[(0x400, "depth probe")],
                replacements={0x400: "probe_400"}, main=main)


DROP_DEPTH_MAIN = "\n".join([
    "static uintptr_t depth_base;",
    "static uintptr_t depth_probe;",
    "static int probe_calls;",
    "",
    "void probe_180(struct cpu *c)",
    "{",
    "  probe_calls++;",
    "  depth_probe = depth_base - (uintptr_t)__builtin_frame_address(0);",
    "  c->d[3] = 0x77;",
    "  m68k_rts(c);",
    "}",
    "",
    "int main(void)",
    "{",
    "  char marker;",
    "  depth_base = (uintptr_t)&marker;",
    "  cpu_start(0x000140u);",
    "  push32(SENTINEL);",
    "  fn_000140(&g_cpu);",
    "  uintptr_t normal = depth_probe;",
    "  cpu_start(0x000100u);",
    "  push32(SENTINEL);",
    "  probe_calls = 0;",
    "  fn_000100(&g_cpu);",
    "  while ((g_cpu.pc & 0xFFFFFFu) != (SENTINEL & 0xFFFFFFu)) {",
    "    if (!m68k_resume(&g_cpu)) break;",
    "  }",
    "  failures += check(g_cpu.d[0], 0u, \"d0\");",
    "  failures += check(g_cpu.d[3], 0x77u, \"d3\");",
    "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
    "  failures += check(g_cpu.a[7], STACK, \"a7\");",
    "  failures += check((uint32_t)probe_calls, 1u, \"probe calls\");",
    "  failures += check_le(depth_probe, normal + 16u, \"continuation depth\");",
    "  return failures ? 1 : 0;",
    "}",
])

DROP_DEPTH_ENTRIES = [
    (0x100, "dropping caller"),
    (0x104, "foreign continuation"),
    (0x140, "normal caller"),
    (0x180, "depth probe"),
]


def _drop_depth_rom():
    rom = Rom()
    rom.put(0x100, bsr(0x100, 0x200))
    rom.put(0x104, branch(0x6000, 0x104, 0x180))
    rom.put(0x140, bsr(0x140, 0x240))
    rom.put(0x144, branch(0x6000, 0x144, 0x180))
    rom.put(0x180, moveq(0x77, 3))
    rom.put(0x182, RTS)
    rom.put(0x200, bsr(0x200, 0x300))
    rom.put(0x204, moveq(0x99, 0))
    rom.put(0x206, RTS)
    rom.put(0x240, RTS)
    return rom


def drop_return_to_entry():
    rom = _drop_depth_rom()
    rom.put(0x300, addq_l(4, 7, areg=True))
    rom.put(0x302, RTS)
    return Case("drop return to entry", rom.bytes(), entries=DROP_DEPTH_ENTRIES,
                replacements={0x180: "probe_180"}, main=DROP_DEPTH_MAIN)


def drop_return_jump_on():
    rom = _drop_depth_rom()
    rom.put(0x300, addq_l(4, 7, areg=True))
    rom.put(0x302, words(0x4EF9) + longs(0x500))
    rom.put(0x500, RTS)
    return Case("drop return jump on", rom.bytes(), entries=DROP_DEPTH_ENTRIES,
                replacements={0x180: "probe_180"}, main=DROP_DEPTH_MAIN)


def pea_rts():
    rom = Rom()
    rom.put(0x200, branch(0x6100, 0x200, 0x300))
    rom.put(0x204, move_l(0, 2))
    rom.put(0x206, RTS)
    rom.put(0x300, pea_l(0x500))
    rom.put(0x306, RTS)
    rom.put(0x500, moveq(0xCD, 0))
    rom.put(0x502, RTS)
    main = "\n".join([
        "static uintptr_t depth_base;",
        "static uintptr_t depth_500;",
        "static int probe_calls;",
        "",
        "void probe_500(struct cpu *c)",
        "{",
        "  probe_calls++;",
        "  depth_500 = depth_base - (uintptr_t)__builtin_frame_address(0);",
        "  c->d[0] = 0xFFFFFFCDu;",
        "  m68k_rts(c);",
        "}",
        "",
        "int main(void)",
        "{",
        "  char marker;",
        "  depth_base = (uintptr_t)&marker;",
        "  cpu_start(0x000500u);",
        "  push32(SENTINEL);",
        "  m68k_resume(&g_cpu);",
        "  uintptr_t direct = depth_500;",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  probe_calls = 0;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0xFFFFFFCDu, \"d0\");",
        "  failures += check(g_cpu.d[2], 0xFFFFFFCDu, \"d2\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  failures += check((uint32_t)probe_calls, 1u, \"probe calls\");",
        "  if (depth_500 <= direct + 16u) {",
        "    printf(\"  pea probe not nested: got %lu direct %lu\\n\",",
        "           (unsigned long)depth_500, (unsigned long)direct);",
        "    failures++;",
        "  }",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("pea then rts dispatches and returns", rom.bytes(),
                entries=[(0x500, "pea target")],
                replacements={0x500: "probe_500"}, main=main)


IRQ_SAVED_SR = 0x00FFF500
IRQ_SAVED_PC = 0x00FFF502
IRQ_IN_JOB = 0x00FFF506
IRQ_FLAG = 0x00FFF507
IRQ_COUNTER = 0x00FFF508
IRQ_STUB = 0x150
IRQ_JOB = 0x400
IRQ_JOB_WAIT = 0x40A
IRQ_MAIN_WAIT = 0x20C


def irq_rom(events):
    rom = Rom()
    rom.data[0x78:0x7C] = longs(0x100)
    rom.put(0x100, move_w_sp_to_abs(IRQ_SAVED_SR))
    rom.put(0x106, move_l_disp_sp_to_abs(2, IRQ_SAVED_PC))
    rom.put(0x10E, addq_l_abs(1, IRQ_COUNTER))
    rom.put(0x114, cmpi_l_abs(events, IRQ_COUNTER))
    rom.put(0x11E, branch(0x6600, 0x11E, 0x12A))
    rom.put(0x120, move_l_to_disp_sp(SENTINEL, 2))
    rom.put(0x128, branch(0x6000, 0x128, 0x132))
    rom.put(0x12A, move_l_to_disp_sp(IRQ_STUB, 2))
    rom.put(0x132, move_b_to_abs(1, IRQ_FLAG))
    rom.put(0x13A, words(0x4E73))
    rom.put(0x150, RTS)
    rom.put(0x200, movea_l_imm_to(STACK, 7))
    rom.put(0x206, jsr_abs(0x300))
    rom.put(0x20C, move_b_to_abs(0, IRQ_IN_JOB))
    rom.put(0x214, branch(0x6000, 0x214, 0x200))
    rom.put(0x300, tst_b_abs(IRQ_FLAG))
    rom.put(0x306, branch(0x6700, 0x306, 0x318))
    rom.put(0x308, movea_l_abs_to(IRQ_SAVED_PC, 3))
    rom.put(0x30E, move_w_abs_to_sr(IRQ_SAVED_SR))
    rom.put(0x314, branch(0x6000, 0x314, 0x320))
    rom.put(0x316, NOP)
    rom.put(0x318, movea_l_imm_to(IRQ_JOB, 3))
    rom.put(0x31E, NOP)
    rom.put(0x320, move_b_to_abs(1, IRQ_IN_JOB))
    rom.put(0x328, words(0x4ED3))
    rom.put(0x400, addq_l(1, 5))
    rom.put(0x402, move_b_to_abs(1, 0xA10001))
    rom.put(0x40A, branch(0x6000, 0x40A, 0x400))
    rom.put(0x600, move_w_imm_to_sr(0x2000))
    rom.put(0x604, RTS)
    rom.put(0x620, words(0x4E73))
    return rom


IRQ_ENTRIES = [
    (0x100, "level 6 deferral handler"),
    (0x150, "deferral stub"),
    (0x200, "main loop"),
    (0x20C, "main loop continuation"),
    (0x300, "decoder dispatcher"),
    (0x400, "job instruction 1"),
    (0x40A, "job instruction 2"),
    (0x600, "move to sr probe"),
    (0x620, "rte probe"),
]


def irq_handler_rewrites_pc_body(events, include_depth):
    lines = [
        "static uintptr_t depth_base;",
        "static int trigger_irq_level;",
        "static uint32_t trigger_irq_addr;",
        "",
        "int main(void)",
        "{",
        "  char marker;",
        "  depth_base = (uintptr_t)&marker;",
        "  if (!bus_load_rom(\"rom.bin\")) return 9;",
        "  memset(ram, 0, sizeof ram);",
        "  trigger_irq_level = 6;",
        "  trigger_irq_addr = 0x00A10001u;",
        "  cpu_start(0x000200u);",
        "  m68k_set_sr(&g_cpu, 0x2000);",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[5], %du, \"d5\");" % (events & 0xFFFFFFFF),
        "  failures += check((uint32_t)rd32(0x%08Xu), 0x%08Xu, \"saved pc\");"
        % (IRQ_SAVED_PC, IRQ_JOB_WAIT),
        "  failures += check((uint32_t)rd16(0x%08Xu), 0x2000u, \"saved sr\");"
        % IRQ_SAVED_SR,
        "  failures += check((uint32_t)rd32(0x%08Xu), %du, \"counter\");"
        % (IRQ_COUNTER, events & 0xFFFFFFFF),
        "  failures += check((uint32_t)rd8(0x%08Xu), 1u, \"flag\");" % IRQ_FLAG,
        "  failures += check((uint32_t)rd8(0x%08Xu), 1u, \"in-job flag\");" % IRQ_IN_JOB,
        "  failures += check((uint32_t)ack_count, %du, \"ack count\");"
        % (events & 0xFFFFFFFF),
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK - 4u, \"a7\");",
        "  failures += check(g_cpu.insn_pc, 0x0000013Au, \"insn_pc is the rte\");",
    ]
    if include_depth:
        lines += [
            "  failures += check_le(ack_depth_max, ack_depth_at[9] + 8u, \"ack depth\");",
            "  failures += check_le(ack_depth_max, 4096u, \"ack depth bound\");",
        ]
    lines += [
        "  return failures ? 1 : 0;",
        "}",
    ]
    return "\n".join(lines)


def irq_handler_rewrites_pc():
    rom = irq_rom(12)
    return Case("irq handler rewrites pc", rom.bytes(), entries=IRQ_ENTRIES,
                main=irq_handler_rewrites_pc_body(12, False))


def irq_in_sr_write_unwinds():
    rom = irq_rom(2)
    main = "\n".join([
        "static uintptr_t depth_base;",
        "static int trigger_irq_level;",
        "static uint32_t trigger_irq_addr;",
        "",
        "int main(void)",
        "{",
        "  char marker;",
        "  depth_base = (uintptr_t)&marker;",
        "  if (!bus_load_rom(\"rom.bin\")) return 9;",
        "  memset(ram, 0, sizeof ram);",
        "  cpu_start(0x000600u);",
        "  m68k_set_sr(&g_cpu, 0x2700);",
        "  g_cpu.a[7] = STACK - 4u;",
        "  wr32(g_cpu.a[7], 0x0000020Cu);",
        "  g_cpu.irq = 6;",
        "  fn_000600(&g_cpu);",
        "  failures += check(g_cpu.pc, 0x00000150u, \"move to sr pc is the stub\");",
        "  failures += check(g_cpu.a[7], STACK - 4u, \"move to sr a7\");",
        "  failures += check((uint32_t)ack_count, 1u, \"move to sr ack count\");",
        "  failures += check((uint32_t)rd32(0x%08Xu), 0x00000604u, \"move to sr saved pc\");"
        % IRQ_SAVED_PC,
        "  ack_count = 0;",
        "  memset(ram, 0, sizeof ram);",
        "  cpu_start(0x000620u);",
        "  g_cpu.a[7] = STACK - 8u;",
        "  wr16(STACK - 8u, 0x2000u);",
        "  wr32(STACK - 6u, 0x00000630u);",
        "  wr32(STACK - 2u, 0x00DEAD00u);",
        "  g_cpu.irq = 6;",
        "  fn_000620(&g_cpu);",
        "  failures += check(g_cpu.pc, 0x00000150u, \"rte pc is the stub\");",
        "  failures += check(g_cpu.a[7], STACK - 2u, \"rte a7\");",
        "  failures += check((uint32_t)ack_count, 1u, \"rte ack count\");",
        "  failures += check((uint32_t)rd32(0x%08Xu), 0x00000630u, \"rte saved pc\");"
        % IRQ_SAVED_PC,
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("irq in sr write unwinds", rom.bytes(), entries=IRQ_ENTRIES,
                main=main)


def recursion_same_ret():
    rom = Rom()
    rom.put(0x200, tst_l(0))
    rom.put(0x202, branch(0x6700, 0x202, 0x210))
    rom.put(0x204, subq_l(1, 0))
    rom.put(0x206, bsr(0x206, 0x200))
    rom.put(0x20A, addq_l(1, 1))
    rom.put(0x20C, RTS)
    rom.put(0x210, addq_l(8, 7, areg=True))
    rom.put(0x212, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.d[0] = 3u;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0u, \"d0\");",
        "  failures += check(g_cpu.d[1], 1u, \"d1 (continuation once)\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("recursion same ret", rom.bytes(), main=main)


def unwind_to_run_unknown():
    rom = Rom()
    rom.put(0x200, bsr(0x200, 0x300))
    rom.put(0x204, moveq(0x99, 0))
    rom.put(0x206, RTS)
    rom.put(0x300, addq_l(4, 7, areg=True))
    rom.put(0x302, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(0x00ABCDEEu);",
        "  fn_000200(&g_cpu);",
        "  m68k_run(&g_cpu);",
        "  return 0;",
        "}",
    ])
    return Case("unwind to run unknown", rom.bytes(), main=main, expect_exit=3,
                expect_stderr=["UNKNOWN TARGET ABCDEE", "kind r"])


def replace_slot_soak_main():
    return "\n".join([
        "static uintptr_t depth_base;",
        "static uintptr_t depth_at_ten;",
        "static uintptr_t depth_max;",
        "static unsigned probe_calls;",
        "",
        "void probe_400(struct cpu *c)",
        "{",
        "  probe_calls++;",
        "  uintptr_t depth = depth_base - (uintptr_t)__builtin_frame_address(0);",
        "  if (probe_calls == 10u) depth_at_ten = depth;",
        "  if (depth > depth_max) depth_max = depth;",
        "  c->a[7] -= 4u;",
        "  if (--c->d[7] != 0) wr32(c->a[7], 0x00000200u);",
        "  else wr32(c->a[7], SENTINEL);",
        "  m68k_rts(c);",
        "}",
        "",
        "int main(void)",
        "{",
        "  char marker;",
        "  depth_base = (uintptr_t)&marker;",
        "  cpu_start(0x000200u);",
        "  g_cpu.d[7] = 100000u;",
        "  fn_000200(&g_cpu);",
        "  while ((g_cpu.pc & 0xFFFFFFu) != (SENTINEL & 0xFFFFFFu)) {",
        "    if (!m68k_resume(&g_cpu)) break;",
        "  }",
        "  failures += check(g_cpu.d[7], 0u, \"d7\");",
        "  failures += check((uint32_t)probe_calls, 100000u, \"probe calls\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  failures += check_le(depth_max, depth_at_ten + 8u, \"depth after 100000\");",
        "  failures += check_le(depth_max, 4096u, \"depth bound\");",
        "  return failures ? 1 : 0;",
        "}",
    ])


def replace_slot_soak(name, flags):
    rom = Rom()
    rom.put(0x200, jsr_abs(0x210))
    rom.put(0x206, branch(0x6000, 0x206, 0x200))
    rom.put(0x210, move_l_to_sp(0x400))
    rom.put(0x216, RTS)
    rom.put(0x400, moveq(0, 6))
    rom.put(0x402, RTS)
    return Case(name, rom.bytes(), entries=[(0x400, "depth probe")],
                replacements={0x400: "probe_400"},
                main=replace_slot_soak_main(), cflags=flags)


def soak_replace_slot_100k():
    return replace_slot_soak("soak replace slot 100k", CFLAGS)


def soak_replace_slot_100k_o0():
    return replace_slot_soak("soak replace slot 100k O0", CFLAGS_O0)


def soak_irq_deferral_100k():
    rom = irq_rom(100000)
    return Case("soak irq deferral 100k", rom.bytes(), entries=IRQ_ENTRIES,
                main=irq_handler_rewrites_pc_body(100000, True))


def soak_irq_deferral_100k_o0():
    rom = irq_rom(100000)
    return Case("soak irq deferral 100k O0", rom.bytes(), entries=IRQ_ENTRIES,
                main=irq_handler_rewrites_pc_body(100000, True),
                cflags=CFLAGS_O0)


def untranslated():
    chosen = words(0x4AFC)
    if decode(chosen + NOP * 4, 0).op != "illegal":
        raise AssertionError("0x4AFC is not the illegal opcode")
    rom = Rom()
    rom.put(0x200, moveq(1, 0))
    end = rom.put(0x202, chosen)
    rom.put(end, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  fn_000200(&g_cpu);",
        "  return 0;",
        "}",
    ])
    return Case("untranslated op traps", rom.bytes(), main=main, expect_exit=3,
                expect_stderr=["TRAP pc=000202", "untranslated:"],
                unsupported_op="illegal")


def unknown_target():
    rom = Rom()
    rom.put(0x200, JMP_A0)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  g_cpu.a[0] = 0x00DEAD00u;",
        "  fn_000200(&g_cpu);",
        "  return 0;",
        "}",
    ])
    return Case("unknown indirect target traps", rom.bytes(), main=main,
                expect_exit=3, expect_stderr=["UNKNOWN TARGET DEAD00"])


def replacement():
    rom = Rom()
    rom.put(0x300, moveq(0x11, 0))
    rom.put(0x302, RTS)
    main = "\n".join([
        "void my_repl(struct cpu *c)",
        "{",
        "  c->d[0] = 0xBEEFu;",
        "}",
        "",
        "int main(void)",
        "{",
        "  cpu_start(0x000300u);",
        "  push32(SENTINEL);",
        "  orig_000300(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0x11u, \"orig d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"orig pc\");",
        "  cpu_start(0x000300u);",
        "  fn_000300(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0xBEEFu, \"replacement d0\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("replacement keeps orig", rom.bytes(), main=main,
                replacements={0x300: "my_repl"})


def external_replacement():
    rom = Rom()
    rom.put(0x200, words(0x4EB9) + longs(0x00FF9000))
    rom.put(0x206, move_l(0, 2))
    rom.put(0x208, RTS)
    main = "\n".join([
        "void ram_fn(struct cpu *c)",
        "{",
        "  c->d[0] = 0x42u;",
        "  c->pc = rd32(c->a[7]);",
        "  c->a[7] += 4;",
        "}",
        "",
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0x42u, \"d0\");",
        "  failures += check(g_cpu.d[2], 0x42u, \"d2\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("external replacement called directly", rom.bytes(), main=main,
                replacements={0xFF9000: "ram_fn"},
                source_checks=[("fn_FF9000(c);", True),
                               ("jump_kind = 'c'", False)])


def segment():
    code = moveq(0x5A, 0) + RTS
    base = 0xFF9000
    rom = Rom()
    main = "\n".join([
        "static const uint8_t expected[%d] = {%s};" % (
            len(code), ", ".join("0x%02X" % byte for byte in code)),
        "",
        "int main(int argc, char **argv)",
        "{",
        "  int differ = argc > 1 && strcmp(argv[1], \"differ\") == 0;",
        "  memcpy(&ram[0x9000], expected, sizeof expected);",
        "  if (differ) ram[0x9002] ^= 0x01;",
        "  cpu_start(0x00FF9000u);",
        "  push32(SENTINEL);",
        "  fn_FF9000(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0x5Au, \"d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("segment guard", rom.bytes(), main=main,
                entries=[(base, "ram code")],
                segments=[(base, code, "ram_code")])


def call_return_to_foreign_entry():
    rom = Rom()
    rom.put(0x200, branch(0x6700, 0x200, 0x210))
    rom.put(0x202, branch(0x6100, 0x202, 0x400))
    rom.put(0x206, moveq(1, 0))
    rom.put(0x208, RTS)
    rom.put(0x210, moveq(2, 1))
    rom.put(0x212, RTS)
    rom.put(0x400, RTS)
    main = call_checks(0x200, [
        "failures += check(g_cpu.d[0], 1u, \"d0 (returned to 0x206)\");",
        "failures += check(g_cpu.d[1], 0u, \"d1 (0x210 must not run)\");",
    ])
    return Case("call returns to a foreign entry", rom.bytes(),
                entries=[(0x206, "H")], main=main)


def call_return_inside_function():
    rom = Rom()
    rom.put(0x200, branch(0x6100, 0x200, 0x400))
    rom.put(0x204, moveq(0x31, 0))
    rom.put(0x206, addq_l(1, 1))
    rom.put(0x208, RTS)
    rom.put(0x400, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0x31u, \"d0\");",
        "  failures += check(g_cpu.d[1], 1u, \"d1 (return address ran once)\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("call returns inside its function", rom.bytes(), main=main)


def irq_handler_pea_rts():
    rom = Rom()
    rom.data[0x70:0x74] = longs(0x300)
    rom.put(0x300, pea_l(0x310))
    rom.put(0x306, RTS)
    rom.put(0x310, moveq(5, 3))
    rom.put(0x312, words(0x4E73))
    main = "\n".join([
        "int main(void)",
        "{",
        "  if (!bus_load_rom(\"rom.bin\")) return 9;",
        "  cpu_start(0x000200u);",
        "  g_cpu.irq = 4; g_cpu.imask = 0;",
        "  failures += check((uint32_t)m68k_irq(&g_cpu, SENTINEL), 0u, \"status\");",
        "  failures += check(g_cpu.d[3], 5u, \"d3\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("interrupt handler jumps by pea and rts", rom.bytes(),
                entries=[(0x310, "handler continuation")], main=main)


def hardware_sees_start_time():
    rom = Rom()
    rom.put(0x200, moveq(1, 0))
    rom.put(0x202, words(0x3239) + longs(0xC00004))
    rom.put(0x208, RTS)
    main = call_checks(0x200, [
        "failures += check((uint32_t)io_seen_cycles, 28u, \"io saw the instruction start time\");",
    ])
    return Case("hardware sees the instruction start time", rom.bytes(), main=main)


def movem_extra_cycles_are_pending():
    rom = Rom()
    end = rom.put(0x200, words(0x48F9, 0x0003) + longs(0x00C00000))
    end = rom.put(end, words(0x3039) + longs(0xC00004))
    rom.put(end, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  fn_000200(&g_cpu);",
        "  failures += check((uint32_t)io_writes, 4u, \"movem write count\");",
        "  for (int i = 0; i < 4 && i < io_writes; i++)",
        "    failures += check((uint32_t)io_write_at[i], 0u, \"movem write time\");",
        "  failures += check((uint32_t)io_read_at[0], 32u * 7u, \"next instruction start\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("movem-extra-cycles-are-pending", rom.bytes(), main=main,
                source_checks=[("c->cycles +=", False)])


SEGMENT_PC_HIGH_CODE = (
    words(0x41FA, 0x0002)
    + words(0x6100, 0x000A)
    + RTS
    + words(0x4E71, 0x4E71, 0x4E71)
    + words(0x2017)
    + RTS
)


def segment_pc_high(explicit, name):
    base = 0xFF9000
    code = SEGMENT_PC_HIGH_CODE
    rom = Rom()
    rom.put(0x200, words(0x4EF8, 0x9000))
    spec = (base, code, "ram_code", explicit) if explicit else (base, code, "ram_code")
    main = "\n".join([
        "static const uint8_t expected[%d] = {%s};" % (
            len(code), ", ".join("0x%02X" % byte for byte in code)),
        "",
        "int main(void)",
        "{",
        "  memcpy(&ram[0x9000], expected, sizeof expected);",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.a[0], 0xFFFF9004u, \"lea (2,pc) value\");",
        "  failures += check(g_cpu.d[0], 0xFFFF9008u, \"pushed return address\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case(name, rom.bytes(), main=main, segments=[spec])


def irq_inside_move_to_sr():
    rom = Rom()
    rom.data[0x70:0x74] = longs(0x300)
    rom.put(0x200, words(0x46FC, 0x2300))
    rom.put(0x204, moveq(1, 0))
    rom.put(0x206, RTS)
    rom.put(0x300, words(0x3039) + longs(0xC00004))
    rom.put(0x306, words(0x31D7, 0xF500))
    rom.put(0x30A, words(0x21EF, 0x0002, 0xF502))
    rom.put(0x310, words(0x4E73))
    main = "\n".join([
        "int main(void)",
        "{",
        "  if (!bus_load_rom(\"rom.bin\")) return 9;",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.irq = 4;",
        "  g_cpu.imask = 7;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 1u, \"moveq ran after the handler\");",
        "  failures += check((uint32_t)rd16(0xFFFFF500u), 0x2300u, \"stacked sr\");",
        "  failures += check(rd32(0xFFFFF502u), 0x00000204u, \"stacked pc\");",
        "  failures += check((uint32_t)ack_count, 1u, \"ack count\");",
        "  failures += check((uint32_t)ack_levels[0], 4u, \"ack level\");",
        "  failures += check((uint32_t)ack_at[0], 0u, \"ack time\");",
        "  failures += check((uint32_t)io_read_at[0], 462u, \"handler first instruction\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("irq-inside-move-to-sr", rom.bytes(), main=main)


def irq_inside_rte():
    rom = Rom()
    rom.data[0x70:0x74] = longs(0x400)
    rom.data[0x78:0x7C] = longs(0x300)
    rom.put(0x300, words(0x31FC, 0x0001, 0xF500))
    rom.put(0x306, words(0x3EBC, 0x2300))
    rom.put(0x30A, words(0x4E73))
    rom.put(0x400, words(0x31FC, 0x0002, 0xF500))
    rom.put(0x406, words(0x21EF, 0x0002, 0xF502))
    rom.put(0x40C, words(0x4E73))
    main = "\n".join([
        "int main(void)",
        "{",
        "  if (!bus_load_rom(\"rom.bin\")) return 9;",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  m68k_set_sr(&g_cpu, 0x2000);",
        "  ack_next[0] = 4;",
        "  g_cpu.irq = 6;",
        "  g_cpu.cycle_end = (int64_t)1 << 60;",
        "  failures += check((uint32_t)m68k_irq(&g_cpu, 0x00002000u), 0u, \"status\");",
        "  failures += check((uint32_t)rd16(0xFFFFF500u), 2u, \"handler order\");",
        "  failures += check(rd32(0xFFFFF502u), 0x00002000u, \"level 4 stacked pc\");",
        "  failures += check((uint32_t)ack_count, 2u, \"ack count\");",
        "  failures += check((uint32_t)ack_levels[0], 6u, \"first ack level\");",
        "  failures += check((uint32_t)ack_levels[1], 4u, \"second ack level\");",
        "  failures += check(g_cpu.a[7], STACK - 4u, \"a7 restored\");",
        "  failures += check(g_cpu.pc, 0x00002000u, \"return pc\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("irq-inside-rte", rom.bytes(), main=main)


def irq_negative_cases():
    rom = Rom()
    rom.data[0x70:0x74] = longs(0x500)
    rom.put(0x200, words(0x007C, 0x0700, 0x4E75))
    rom.put(0x300, words(0x027C, 0xFDFF, 0x4E75))
    rom.put(0x400, words(0x44FC, 0x2400, 0x4E75))
    rom.put(0x500, words(0x31FC, 0x0001, 0xF504, 0x4E73))
    main = "\n".join([
        "int main(void)",
        "{",
        "  if (!bus_load_rom(\"rom.bin\")) return 9;",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  m68k_set_sr(&g_cpu, 0x2000);",
        "  g_cpu.irq = 4;",
        "  fn_000200(&g_cpu);",
        "  failures += check((uint32_t)ack_count, 0u, \"ori #$0700,sr accepted\");",
        "  failures += check((uint32_t)rd16(0xFFFFF504u), 0u, \"ori handler ran\");",
        "  ack_count = 0;",
        "  cpu_start(0x000300u);",
        "  push32(SENTINEL);",
        "  m68k_set_sr(&g_cpu, 0x2700);",
        "  g_cpu.irq = 4;",
        "  fn_000300(&g_cpu);",
        "  failures += check((uint32_t)ack_count, 0u, \"andi #$fdff,sr accepted\");",
        "  failures += check((uint32_t)rd16(0xFFFFF504u), 0u, \"andi handler ran\");",
        "  ack_count = 0;",
        "  cpu_start(0x000400u);",
        "  push32(SENTINEL);",
        "  m68k_set_sr(&g_cpu, 0x2000);",
        "  g_cpu.irq = 4;",
        "  fn_000400(&g_cpu);",
        "  failures += check((uint32_t)ack_count, 0u, \"ccr write accepted\");",
        "  failures += check((uint32_t)rd16(0xFFFFF504u), 0u, \"ccr handler ran\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("irq-negative-cases", rom.bytes(), main=main,
                entries=[(0x300, "irq negative andi"), (0x400, "irq negative ccr")])


def conditional_tail_loop():
    rom = Rom()
    rom.put(0x200, subq_l(1, 0))
    rom.put(0x202, branch(0x6600, 0x202, 0x210))
    rom.put(0x204, RTS)
    rom.put(0x210, branch(0x6000, 0x210, 0x200))
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.d[0] = 5000000u;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0u, \"d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("conditional tail call loop at -O0", rom.bytes(),
                entries=[(0x210, "loop B")], main=main, cflags=CFLAGS_O0)


def indirect_jump_loop():
    rom = Rom()
    rom.put(0x200, subq_l(1, 0))
    rom.put(0x202, branch(0x6700, 0x202, 0x20C))
    rom.put(0x204, movea_imm_l(0x210, 0))
    rom.put(0x20A, JMP_A0)
    rom.put(0x20C, RTS)
    rom.put(0x210, movea_imm_l(0x200, 0))
    rom.put(0x216, JMP_A0)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.d[0] = 5000000u;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.d[0], 0u, \"d0\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("indirect jump loop at -O0", rom.bytes(),
                entries=[(0x210, "loop B")], main=main, cflags=CFLAGS_O0)


def move_a6_to_usp_and_back():
    rom = Rom()
    rom.put(0x200, words(0x4E66))
    rom.put(0x202, words(0x4E68))
    rom.put(0x204, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.a[6] = 0x12345678u;",
        "  g_cpu.a[0] = 0xDEADBEEFu;",
        "  g_cpu.x = g_cpu.n = g_cpu.z = g_cpu.v = g_cpu.c = 1;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.a[0], 0x12345678u, \"a0 after move usp,a0\");",
        "  failures += check(g_cpu.a[6], 0x12345678u, \"a6 unchanged\");",
        "  failures += check(g_cpu.usp, 0x12345678u, \"usp stores a6\");",
        "  failures += check(g_cpu.x, 1u, \"x unchanged\");",
        "  failures += check(g_cpu.n, 1u, \"n unchanged\");",
        "  failures += check(g_cpu.z, 1u, \"z unchanged\");",
        "  failures += check(g_cpu.v, 1u, \"v unchanged\");",
        "  failures += check(g_cpu.c, 1u, \"c unchanged\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("move a6 to usp and back to a0", rom.bytes(), main=main)


def move_usp_forms_do_not_trap():
    rom = Rom()
    rom.put(0x200, words(0x4E60))
    rom.put(0x202, words(0x4E69))
    rom.put(0x204, RTS)
    main = "\n".join([
        "int main(void)",
        "{",
        "  cpu_start(0x000200u);",
        "  push32(SENTINEL);",
        "  g_cpu.a[0] = 0xCAFEBABEu;",
        "  g_cpu.a[1] = 0u;",
        "  fn_000200(&g_cpu);",
        "  failures += check(g_cpu.a[1], 0xCAFEBABEu, \"a1 after move usp,a1\");",
        "  failures += check(g_cpu.pc, SENTINEL, \"pc\");",
        "  failures += check(g_cpu.a[7], STACK, \"a7\");",
        "  return failures ? 1 : 0;",
        "}",
    ])
    return Case("both move usp forms do not trap", rom.bytes(), main=main)


def return_address_24bit():
    rom = Rom()
    rom.put(0x200, branch(0x6100, 0x200, 0x400))
    rom.put(0x204, addq_l(1, 0))
    rom.put(0x206, RTS)
    rom.put(0x400, words(0x2EBC) + longs(0x80000204))
    rom.put(0x406, RTS)
    main = call_checks(0x200, [
        "failures += check(g_cpu.d[0], 1u, \"continuation ran once\");",
    ])
    return Case("pushed return address is masked to 24 bits", rom.bytes(),
                main=main)


class _FakeInsn:
    def __init__(self, addr, length=4):
        self.addr = addr
        self.length = length


class _FakeCtx:
    def __init__(self, insn):
        self.insn = insn
        self.lines = []
        self.number = 0

    def emit(self, line):
        self.lines.append(line)

    def new(self, hint):
        self.number += 1
        return "%s%d" % (hint, self.number)


def flow_continuation_checks():
    errors = []

    function = type("FakeFunction", (), {})()
    function.insns = {
        0x200: _FakeInsn(0x200),
        0x202: _FakeInsn(0x202),
        0x206: _FakeInsn(0x206, 2),
    }
    flow = ProgramFlow(function, {}, set(), ProgramStats(), lambda addr: addr)

    ctx = _FakeCtx(_FakeInsn(0x200))
    flow.call(ctx, 0x400, 0x206)
    if ctx.lines[-1] != "goto L_000206;":
        errors.append("later block: last line is %r" % ctx.lines[-1])

    ctx = _FakeCtx(_FakeInsn(0x200))
    flow.call(ctx, 0x400, 0x202)
    if not ctx.lines[-1].startswith("while ((c->pc & 0xFFFFFFu) != 0x00000202u)"):
        errors.append("next block: last line is %r" % ctx.lines[-1])
    probe = ctx.lines[-4:-1]
    if probe != [
        "#ifdef M68K_TRACE",
        "if ((c->pc & 0xFFFFFFu) != 0x00000202u) m68k_stack_abandon(c, return_slot);",
        "#endif",
    ]:
        errors.append("abandon probe before the resume loop is %r" % (probe,))
    resume = ctx.lines[-1]
    if not resume.startswith("while ((c->pc & 0xFFFFFFu) != 0x00000202u)"):
        errors.append("resume loop is %r" % resume)
    if "m68k_slot_popped(c, return_slot)" not in resume:
        errors.append("resume loop does not test the return slot: %r" % resume)

    return errors


def make_cases():
    return [
        straight_line(),
        dbf_loop(),
        bsr_rts(),
        conditional_branch(),
        conditional_tail(),
        tail_call(),
        fallthrough_entry(),
        indirect_jmp(),
        indirect_jsr(),
        drop_return(),
        drop_return_to_entry(),
        drop_return_jump_on(),
        pea_rts(),
        replace_slot_unwinds(),
        irq_handler_rewrites_pc(),
        irq_in_sr_write_unwinds(),
        recursion_same_ret(),
        unwind_to_run_unknown(),
        soak_replace_slot_100k(),
        soak_replace_slot_100k_o0(),
        soak_irq_deferral_100k(),
        soak_irq_deferral_100k_o0(),
        untranslated(),
        unknown_target(),
        replacement(),
        external_replacement(),
        segment(),
        segment_pc_high("FF", "segment-pc-high-explicit"),
        segment_pc_high(None, "segment-pc-high-inferred"),
        call_return_to_foreign_entry(),
        call_return_inside_function(),
        irq_handler_pea_rts(),
        hardware_sees_start_time(),
        movem_extra_cycles_are_pending(),
        irq_inside_move_to_sr(),
        irq_inside_rte(),
        irq_negative_cases(),
        conditional_tail_loop(),
        indirect_jump_loop(),
        return_address_24bit(),
        move_a6_to_usp_and_back(),
        move_usp_forms_do_not_trap(),
    ]


def run_case(case, directory):
    binary, error = compile_case(case, directory)
    if error is not None:
        return error
    if case.source_checks:
        sources = glob.glob(os.path.join(directory, "gen", "gen_*.c"))
        text = ""
        for path in sources:
            with open(path, "r", encoding="utf-8") as handle:
                text += handle.read()
        for needle, present in case.source_checks:
            if (needle in text) != present:
                return "generated C %s %r" % (
                    "lacks" if present else "contains", needle
                )
    error = run_binary(binary, directory, case.args, case.expect_exit,
                       case.expect_stderr)
    if error is None and case.name == "segment guard":
        error = run_binary(binary, directory, ("differ",), 3,
                           ("RAM code differs",))
    return error


def main():
    if os.path.isdir(BUILD):
        shutil.rmtree(BUILD)
    os.makedirs(BUILD)
    failures = 0
    cases = make_cases()
    for case in cases:
        directory = os.path.join(BUILD, case.name.replace(" ", "_"))
        try:
            error = run_case(case, directory)
        except Exception as failure:
            error = "%s: %s" % (type(failure).__name__, failure)
        if error is None:
            print("ok %s" % case.name)
        else:
            failures += 1
            print("not ok %s: %s" % (case.name, error))
    direct = flow_continuation_checks()
    if direct:
        failures += 1
        print("not ok flow continuation: %s" % "; ".join(direct))
    else:
        print("ok flow continuation")
    total = len(cases) + 1
    if failures:
        print("FAIL: check-translate-unit %d of %d tests failed" % (failures, total))
        return 1
    print("unit tests: %d passed" % total)
    return 0


if __name__ == "__main__":
    sys.exit(main())
