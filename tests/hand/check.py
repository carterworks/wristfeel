#!/usr/bin/env python3
"""check-hand-helpers: prove m68k_hand.h is the translator's own idiom.

Every case is a tiny 68000 function translated by the real pipeline
(tools/translate.py).  The generated C and a hand-written function that uses
only src/platform/m68k_hand.h run from the same 2000 random CPU and memory
states; every field of struct cpu and all of work RAM must match.
"""

import argparse
import glob
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUILD = os.path.join(ROOT, "build", "tests", "hand")
GEN = os.path.join(BUILD, "gen")
PLATFORM = os.path.join(ROOT, "src", "platform")
STATES = 2000

sys.path.insert(0, os.path.join(ROOT, "tools"))

import translate as translator
from m68k.cycles import base_cost
from m68k.decode import CC_NAMES, decode

SIZE_NAMES = {1: "b", 2: "w", 4: "l"}
SIZE_BITS = {1: 0, 2: 1, 4: 2}
ALU_BASE = {"add": 0xD000, "sub": 0x9000, "cmp": 0xB000,
            "and": 0xC000, "or": 0x8000}
MOVE_BASE = {1: 0x1000, 2: 0x3000, 4: 0x2000}


def words(*values):
    return b"".join(word.to_bytes(2, "big") for word in values)


def longs(*values):
    return b"".join((value & 0xFFFFFFFF).to_bytes(4, "big") for value in values)


def size_mask(size):
    return (1 << (8 * size)) - 1


def mask_literal(size):
    return "0x%08Xu" % size_mask(size)


def keep_literal(size):
    return "0x%08Xu" % ((~size_mask(size)) & 0xFFFFFFFF)


def move_code(size, src, dst):
    return words(MOVE_BASE[size] | (dst << 9) | src)


def alu_code(op, size, src, dst):
    return words(ALU_BASE[op] | (dst << 9) | (SIZE_BITS[size] << 6) | src)


def eor_code(size, src, dst):
    return words(0xB100 | (src << 9) | (SIZE_BITS[size] << 6) | dst)


def moveq_code(value, reg):
    return words(0x7000 | (reg << 9) | (value & 0xFF))


def scc_code(cond, reg):
    return words(0x50C0 | (cond << 8) | reg)


def bcc_code(cond, addr, target):
    displacement = target - (addr + 2)
    if -128 <= displacement <= 127:
        return words(0x6000 | (cond << 8) | (displacement & 0xFF))
    return words(0x6000 | (cond << 8), displacement & 0xFFFF)


def bsr_code(addr, target):
    displacement = target - (addr + 2)
    return words(0x6100, displacement & 0xFFFF)


def jsr_abs_code(target):
    return words(0x4EB9) + longs(target)


RTS = words(0x4E75)
NOP = 0x4E71
JSR_A0 = words(0x4E90)
JMP_A0 = words(0x4ED0)


class Rom:
    def __init__(self, reset=0x200, size=0x4000):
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


class HandCase:
    def __init__(self, name, entry, body, setup=None, detect=False):
        self.name = name
        self.entry = entry
        self.body = body
        self.setup = setup
        self.detect = detect


class Builder:
    def __init__(self):
        self.rom = Rom()
        self.rom.put(0x200, RTS)
        self.entries = {0x200: "reset"}
        self.cases = []
        self.named = {}
        self.setup = {}
        self.extra_functions = []
        self.detect_functions = {}
        self.simple_next = 0x1000
        self.segment_base = 0xFF9000
        self.segment = None

    def entry(self, addr, note):
        self.entries[addr] = note

    def add(self, case):
        assert case.name not in self.named
        self.cases.append(case)
        self.named[case.name] = case

    def alloc_simple(self):
        addr = self.simple_next
        self.simple_next += 0x20
        assert self.simple_next <= 0x2000
        return addr

    def cost(self, addr):
        insn = decode(self.rom.data, addr)
        assert insn.op != "illegal", "illegal instruction at %06X" % addr
        return base_cost(insn) * 7

    def check_insn(self, addr, op=None, size=None, cond=None):
        insn = decode(self.rom.data, addr)
        assert insn.op != "illegal", "illegal instruction at %06X" % addr
        if op is not None:
            assert insn.op == op, "%06X is %s, expected %s" % (addr, insn.op, op)
        if size is not None:
            assert insn.size == size, "%06X has size %d" % (addr, insn.size)
        if cond is not None:
            assert insn.cond == cond, "%06X has cond %d" % (addr, insn.cond)
        return insn


def condition(cond):
    return "m68k_cc_%s(c)" % CC_NAMES[cond]


def write_d0(size, expression):
    if size == 4:
        return ["  c->d[0] = %s;" % expression]
    return ["  c->d[0] = (c->d[0] & %s) | ((%s) & %s);"
            % (keep_literal(size), expression, mask_literal(size))]


def move_body(size):
    bits = size * 8

    def body(entry, cost):
        return ([
            "{",
            "  uint32_t value = c->d[1] & %s;" % mask_literal(size),
            *write_d0(size, "value"),
            "  m68k_flags_move%d(c, value);" % bits,
            "}",
        ])
    return body


def arith_body(op, size):
    bits = size * 8
    mask = mask_literal(size)

    def body(entry, cost):
        if op == "add":
            result = "(src + dst) & %s" % mask
            flags = "m68k_flags_add%d(c, src, dst, result);" % bits
        else:
            result = "(dst - src) & %s" % mask
            flags = "m68k_flags_%s%d(c, src, dst, result);" % (
                "cmp" if op == "cmp" else "sub", bits)
        lines = [
            "{",
            "  uint32_t src = c->d[1] & %s;" % mask,
            "  uint32_t dst = c->d[0] & %s;" % mask,
            "  uint32_t result = %s;" % result,
            "  " + flags,
        ]
        if op != "cmp":
            lines += write_d0(size, "result")
        lines.append("}")
        return lines
    return body


def logic_body(op, size):
    bits = size * 8
    mask = mask_literal(size)
    operator = {"and": "&", "or": "|", "eor": "^"}[op]

    def body(entry, cost):
        return ([
            "{",
            "  uint32_t src = c->d[1] & %s;" % mask,
            "  uint32_t dst = c->d[0] & %s;" % mask,
            "  uint32_t result = (src %s dst) & %s;" % (operator, mask),
            "  m68k_flags_logic%d(c, result);" % bits,
            *write_d0(size, "result"),
            "}",
        ])
    return body


def add_simple(builder, name, code, body_fn, op, size=None, cond=None,
               lead=b""):
    entry = builder.alloc_simple()
    site = entry + len(lead)
    builder.rom.put(entry, lead + code + RTS)
    builder.check_insn(site, op=op, size=size, cond=cond)
    cost = builder.cost(site)
    rts_addr = site + len(code)
    builder.check_insn(rts_addr, op="rts")
    body = ["SYNC(0x%08X);" % entry]
    if lead:
        builder.check_insn(entry, op="nop")
        body.append("CHARGE(%d);" % builder.cost(entry))
    body.append("CHARGE(%d);" % cost)
    body += body_fn(site, cost)
    body += [
        "SYNC(0x%08X);" % rts_addr,
        "CHARGE(%d);" % builder.cost(rts_addr),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, name)
    builder.add(HandCase(name, entry, "\n".join(body)))


def multiply_body(signed):
    def body(entry, cost):
        if signed:
            return [
                "{",
                "  uint32_t source = c->d[1] & 0x0000FFFFu;",
                "  CHARGE(7 * m68k_muls_extra_cycles((uint16_t)source));",
                "  uint32_t result = (uint32_t)((int32_t)(int16_t)source",
                "                    * (int32_t)(int16_t)(c->d[0] & 0x0000FFFFu));",
                "  c->d[0] = result;",
                "  m68k_flags_logic32(c, result);",
                "}",
            ]
        return [
            "{",
            "  uint32_t source = c->d[1] & 0x0000FFFFu;",
            "  CHARGE(7 * m68k_mulu_extra_cycles((uint16_t)source));",
            "  uint32_t result = source * (c->d[0] & 0x0000FFFFu);",
            "  c->d[0] = result;",
            "  m68k_flags_logic32(c, result);",
            "}",
        ]
    return body


def divide_body(signed):
    def body(entry, cost):
        lines = [
            "{",
            "  uint32_t divisor = c->d[1] & 0x0000FFFFu;",
            "  if (divisor == 0) m68k_divide_by_zero(c, 0x%08Xu);" % entry,
            "  uint32_t dividend = c->d[0];",
        ]
        if signed:
            lines += [
                "  unsigned cycles = m68k_divs_cycles(dividend, (uint16_t)divisor);",
                "  CHARGE(7 * cycles);",
                "  if (dividend == 0x80000000u && divisor == 0x0000FFFFu) {",
                "    c->d[0] = 0;",
                "    m68k_flags_logic16(c, 0);",
                "  } else {",
                "    int32_t quotient = (int32_t)dividend / (int16_t)divisor;",
                "    int32_t remainder = (int32_t)dividend % (int16_t)divisor;",
                "    if (quotient < -32768 || quotient > 32767) {",
                "      c->v = 1;",
                "    } else {",
                "      c->d[0] = (uint32_t)(uint16_t)quotient",
                "                | ((uint32_t)remainder << 16);",
                "      m68k_flags_logic16(c, (uint32_t)quotient);",
                "    }",
                "  }",
                "  m68k_refresh_skip(c, 7 * (int64_t)cycles);",
                "}",
            ]
        else:
            lines += [
                "  unsigned cycles = m68k_divu_cycles(dividend, (uint16_t)divisor);",
                "  CHARGE(7 * cycles);",
                "  uint32_t quotient = dividend / divisor;",
                "  if (quotient > 0x0000FFFFu) {",
                "    c->v = 1;",
                "  } else {",
                "    c->d[0] = quotient | ((dividend % divisor) << 16);",
                "    m68k_flags_logic16(c, quotient);",
                "    m68k_refresh_skip(c, 7 * (int64_t)cycles);",
                "  }",
                "}",
            ]
        return lines
    return body


DIVIDE_SETUP = (
    "static void setup_divide(struct cpu *c)\n{\n"
    "  if ((c->d[1] & 0x0000FFFFu) == 0) c->d[1] |= 1u;\n"
    "  c->d[0] = (uint32_t)((int32_t)c->d[0] >> (c->d[2] & 31u));\n"
    "  if (((c->d[2] >> 8) & 63u) == 0) {\n"
    "    c->d[0] = 0x80000000u;\n"
    "    c->d[1] |= 0x0000FFFFu;\n"
    "  }\n}"
)


def add_muldiv_cases(builder):
    for name, opcode, op, body_fn in (
            ("mulu.w", 0xC0C1, "mulu", multiply_body(False)),
            ("muls.w", 0xC1C1, "muls", multiply_body(True)),
            ("divu.w", 0x80C1, "divu", divide_body(False)),
            ("divs.w", 0x81C1, "divs", divide_body(True))):
        add_simple(builder, name, words(opcode), body_fn, op, size=2)
        if not op.startswith("div"):
            continue
        builder.named[name].setup = "setup_divide"
        # A nop first puts the divide past the entry's SYNC, so the trap site
        # check sees whether m68k_divide_by_zero names the divide itself. The
        # hand side charges the nop in the same lump, so these cases keep the
        # refresh deadline past the case; the cases above test the timing.
        add_simple(builder, name + "-site", words(opcode), body_fn, op,
                   size=2, lead=words(NOP))
        builder.named[name + "-site"].setup = "setup_divide_site"
    builder.setup["setup_divide"] = DIVIDE_SETUP
    builder.setup["setup_divide_site"] = (
        "static void setup_divide_site(struct cpu *c)\n{\n"
        "  setup_divide(c);\n"
        "  c->refresh_deadline = c->cycles + ((int64_t)1 << 40);\n}")


def add_scc(builder, cond):
    name = "scc.%s" % CC_NAMES[cond]
    entry = builder.alloc_simple()
    code = scc_code(cond, 0)
    builder.rom.put(entry, code + RTS)
    builder.check_insn(entry, op="scc", cond=cond)
    cost = builder.cost(entry)
    rts_addr = entry + len(code)
    call = condition(cond)
    body = ["SYNC(0x%08X);" % entry, "CHARGE(%d);" % cost]
    if cond != 0:
        body.append("CHARGE(%s ? 14 : 0);" % call)
    body += [
        "{",
        "  uint32_t value = %s ? 0xFFu : 0u;" % call,
        "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | value;",
        "}",
        "SYNC(0x%08X);" % rts_addr,
        "CHARGE(%d);" % builder.cost(rts_addr),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, name)
    builder.add(HandCase(name, entry, "\n".join(body)))


def add_bcc(builder, cond):
    name = "bcc.%s" % CC_NAMES[cond]
    entry = builder.alloc_simple()
    target = entry + 6
    builder.rom.put(entry, bcc_code(cond, entry, target) + moveq_code(1, 0)
                    + RTS + moveq_code(2, 1) + RTS)
    builder.check_insn(entry, op="bcc", cond=cond)
    builder.check_insn(entry + 2, op="moveq")
    builder.check_insn(entry + 4, op="rts")
    builder.check_insn(target, op="moveq")
    builder.check_insn(target + 2, op="rts")
    call = condition(cond)
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "CHARGE(%s ? 0 : -14);" % call,
        "if (%s) goto L_TAKEN_%06X;" % (call, target),
        "SYNC(0x%08X);" % (entry + 2),
        "CHARGE(%d);" % builder.cost(entry + 2),
        "c->d[0] = 0x00000001u;",
        "m68k_flags_move32(c, 0x00000001u);",
        "SYNC(0x%08X);" % (entry + 4),
        "CHARGE(%d);" % builder.cost(entry + 4),
        "m68k_rts(c);",
        "return;",
        "L_TAKEN_%06X:" % target,
        "SYNC(0x%08X);" % target,
        "CHARGE(%d);" % builder.cost(target),
        "c->d[1] = 0x00000002u;",
        "m68k_flags_move32(c, 0x00000002u);",
        "SYNC(0x%08X);" % (target + 2),
        "CHARGE(%d);" % builder.cost(target + 2),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, name)
    builder.add(HandCase(name, entry, "\n".join(body)))


def add_rts(builder):
    entry = builder.alloc_simple()
    builder.rom.put(entry, RTS)
    builder.check_insn(entry, op="rts")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, "rts")
    builder.add(HandCase("rts", entry, "\n".join(body)))


def callee(builder, addr, code, note):
    builder.rom.put(addr, code + RTS)
    builder.entry(addr, note)
    return addr


def add_call_cases(builder):
    normal = callee(builder, 0x3000, moveq_code(7, 1), "normal callee")
    drop = callee(builder, 0x3020, words(0x588F), "drop return callee")
    redirect = callee(builder, 0x3040,
                      words(0x2EBC) + longs(0x3100), "redirect callee")
    jsr_abs_target = callee(builder, 0x3060, moveq_code(7, 1),
                            "jsr abs callee")
    jsr_ind_target = callee(builder, 0x3080, moveq_code(7, 1),
                            "jsr indirect callee")
    jmp_ind_target = callee(builder, 0x30A0, moveq_code(5, 4),
                            "jmp indirect callee")
    owner_callee = callee(builder, 0x30C0, moveq_code(7, 1),
                          "owner continuation callee")
    redirect_target = callee(builder, 0x3100, moveq_code(9, 2),
                             "redirect target")

    entry = 0x2000
    builder.rom.put(entry, bsr_code(entry, normal) + moveq_code(1, 2) + RTS)
    builder.check_insn(entry, op="bsr")
    builder.check_insn(entry + 4, op="moveq")
    builder.check_insn(entry + 6, op="rts")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "if (!m68k_call(c, fn_%06X, 0x%08Xu)) return;" % (normal, entry + 4),
        "SYNC(0x%08X);" % (entry + 4),
        "CHARGE(%d);" % builder.cost(entry + 4),
        "c->d[2] = 0x00000001u;",
        "m68k_flags_move32(c, 0x00000001u);",
        "SYNC(0x%08X);" % (entry + 6),
        "CHARGE(%d);" % builder.cost(entry + 6),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, "bsr normal")
    builder.add(HandCase("bsr-normal", entry, "\n".join(body)))

    entry = 0x2040
    builder.rom.put(entry, bsr_code(entry, drop) + moveq_code(1, 2) + RTS)
    builder.check_insn(entry, op="bsr")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "if (!m68k_call(c, fn_%06X, 0x%08Xu)) return;" % (drop, entry + 4),
        "SYNC(0x%08X);" % (entry + 4),
        "CHARGE(%d);" % builder.cost(entry + 4),
        "c->d[2] = 0x00000001u;",
        "m68k_flags_move32(c, 0x00000001u);",
        "SYNC(0x%08X);" % (entry + 6),
        "CHARGE(%d);" % builder.cost(entry + 6),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, "bsr drop return")
    builder.add(HandCase("bsr-drop", entry, "\n".join(body)))

    entry = 0x2080
    builder.rom.put(entry, bsr_code(entry, redirect) + moveq_code(1, 2) + RTS)
    builder.check_insn(entry, op="bsr")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "if (!m68k_call(c, fn_%06X, 0x%08Xu)) return;"
        % (redirect, entry + 4),
        "SYNC(0x%08X);" % (entry + 4),
        "CHARGE(%d);" % builder.cost(entry + 4),
        "c->d[2] = 0x00000001u;",
        "m68k_flags_move32(c, 0x00000001u);",
        "SYNC(0x%08X);" % (entry + 6),
        "CHARGE(%d);" % builder.cost(entry + 6),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, "bsr redirect")
    builder.entry(redirect_target, "redirect target")
    builder.add(HandCase("bsr-redirect", entry, "\n".join(body)))

    entry = 0x20C0
    owner = entry + 4
    builder.rom.put(entry, bsr_code(entry, owner_callee) + moveq_code(9, 3) + RTS)
    builder.check_insn(entry, op="bsr")
    builder.check_insn(owner, op="moveq")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "if (!m68k_call(c, fn_%06X, 0x%08Xu)) return;"
        % (owner_callee, owner),
        "__attribute__((musttail)) return fn_%06X(c);" % owner,
    ]
    builder.entry(entry, "bsr owner continuation")
    builder.entry(owner, "owner continuation")
    builder.add(HandCase("bsr-owner", entry, "\n".join(body)))

    entry = 0x2100
    builder.rom.put(entry, jsr_abs_code(jsr_abs_target) + moveq_code(3, 2) + RTS)
    builder.check_insn(entry, op="jsr")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "if (!m68k_call(c, fn_%06X, 0x%08Xu)) return;"
        % (jsr_abs_target, entry + 6),
        "SYNC(0x%08X);" % (entry + 6),
        "CHARGE(%d);" % builder.cost(entry + 6),
        "c->d[2] = 0x00000003u;",
        "m68k_flags_move32(c, 0x00000003u);",
        "SYNC(0x%08X);" % (entry + 8),
        "CHARGE(%d);" % builder.cost(entry + 8),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, "jsr abs")
    builder.add(HandCase("jsr-abs", entry, "\n".join(body)))

    entry = 0x2140
    builder.rom.put(entry, JSR_A0 + moveq_code(3, 2) + RTS)
    builder.check_insn(entry, op="jsr")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "if (!m68k_call_indirect(c, c->a[0], 0x%08Xu, 0x%08Xu)) return;"
        % (entry, entry + 2),
        "SYNC(0x%08X);" % (entry + 2),
        "CHARGE(%d);" % builder.cost(entry + 2),
        "c->d[2] = 0x00000003u;",
        "m68k_flags_move32(c, 0x00000003u);",
        "SYNC(0x%08X);" % (entry + 4),
        "CHARGE(%d);" % builder.cost(entry + 4),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, "jsr indirect")
    builder.add(HandCase("jsr-a0", entry, "\n".join(body),
                         setup="setup_a0_%06X" % entry))
    builder.setup["setup_a0_%06X" % entry] = (
        "static void setup_a0_%06X(struct cpu *c)\n{\n  c->a[0] = 0x%08Xu;\n}"
        % (entry, jsr_ind_target))

    entry = 0x2180
    builder.rom.put(entry, JMP_A0)
    builder.check_insn(entry, op="jmp")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "m68k_jump_to(c, c->a[0], 0x%08Xu);" % entry,
    ]
    builder.entry(entry, "jmp indirect")
    builder.add(HandCase("jmp-a0", entry, "\n".join(body),
                         setup="setup_a0_%06X" % entry))
    builder.setup["setup_a0_%06X" % entry] = (
        "static void setup_a0_%06X(struct cpu *c)\n{\n  c->a[0] = 0x%08Xu;\n}"
        % (entry, jmp_ind_target))

    pea_target = callee(builder, 0x3140, moveq_code(5, 1),
                        "pea resume target")
    pea_callee = callee(builder, 0x3120, words(0x4879) + longs(pea_target),
                        "pea resume callee")
    entry = 0x21C0
    builder.rom.put(entry, bsr_code(entry, pea_callee) + moveq_code(1, 2) + RTS)
    builder.check_insn(entry, op="bsr")
    builder.check_insn(entry + 4, op="moveq")
    body = [
        "SYNC(0x%08X);" % entry,
        "CHARGE(%d);" % builder.cost(entry),
        "if (!m68k_call(c, fn_%06X, 0x%08Xu)) return;"
        % (pea_callee, entry + 4),
        "SYNC(0x%08X);" % (entry + 4),
        "CHARGE(%d);" % builder.cost(entry + 4),
        "c->d[2] = 0x00000001u;",
        "m68k_flags_move32(c, 0x00000001u);",
        "SYNC(0x%08X);" % (entry + 6),
        "CHARGE(%d);" % builder.cost(entry + 6),
        "m68k_rts(c);",
        "return;",
    ]
    builder.entry(entry, "bsr pea resume")
    builder.add(HandCase("bsr-pea", entry, "\n".join(body)))


def add_segment_call_case(builder):
    base = builder.segment_base
    callee = base + 0x40
    segment = bytearray(b"\x4E\x71" * 0x22)
    segment[0:2] = words(0x6100 | (callee - (base + 2)))
    segment[2:4] = moveq_code(1, 2)
    segment[4:6] = RTS
    segment[0x40:0x42] = moveq_code(7, 1)
    segment[0x42:0x44] = RTS
    builder.segment = bytes(segment)
    builder.entry(base, "segment bsr caller")
    builder.entry(callee, "segment bsr callee")
    body = [
        "SYNC(0x%08X);" % (0xFF000000 | base),
        "CHARGE(126);",
        "if (!m68k_call(c, fn_%06X, 0x%08Xu)) return;"
        % (callee, 0xFF000000 | (base + 2)),
        "SYNC(0x%08X);" % (0xFF000000 | (base + 2)),
        "CHARGE(28);",
        "c->d[2] = 0x00000001u;",
        "m68k_flags_move32(c, 0x00000001u);",
        "SYNC(0x%08X);" % (0xFF000000 | (base + 4)),
        "CHARGE(112);",
        "m68k_rts(c);",
        "return;",
    ]
    setup_name = "setup_segment_%06X" % base
    builder.setup[setup_name] = (
        "static void %s(struct cpu *c)\n{\n"
        "  static const uint8_t code[%du] = {%s};\n"
        "  memcpy(&ram[0x%04X], code, sizeof code);\n"
        "  c->a[7] = 0x00FFE000u;\n}"
        % (setup_name, len(segment),
           ", ".join("0x%02X" % byte for byte in segment), base & 0xFFFF)
    )
    builder.add(HandCase("bsr-segment", base, "\n".join(body),
                         setup=setup_name))


def add_detect_cases(builder):
    add16 = builder.named["add.w"]
    src_mask = mask_literal(2)
    body = [
        "static void wrong_flags_add16(struct cpu *c, uint32_t src,",
        "                                   uint32_t dst, uint32_t result)",
        "{",
        "  uint32_t mask = 0x0000FFFFu;",
        "  c->x = c->c = (uint8_t)(((uint64_t)(src & mask)",
        "                          + (uint64_t)(dst & mask)) > mask);",
        "  c->v = (uint8_t)((src >> 15) & 1u);",
        "  c->n = (uint8_t)((result >> 15) & 1u);",
        "  c->z = (uint8_t)((result & mask) == 0);",
        "}",
        "",
        "static void wrong_add16(struct cpu *c)",
        "{",
        "  SYNC(0x%08X);" % add16.entry,
        "  CHARGE(%d);" % builder.cost(add16.entry),
        "  {",
        "    uint32_t src = c->d[1] & %s;" % src_mask,
        "    uint32_t dst = c->d[0] & %s;" % src_mask,
        "    uint32_t result = (src + dst) & %s;" % src_mask,
        "    wrong_flags_add16(c, src, dst, result);",
        "    c->d[0] = (c->d[0] & 0xFFFF0000u) | result;",
        "  }",
        "  SYNC(0x%08X);" % (add16.entry + 2),
        "  CHARGE(112);",
        "  m68k_rts(c);",
        "  return;",
        "}",
    ]
    builder.add(HandCase("detects-add16-v", add16.entry, "", detect=True))
    builder.extra_functions.append("\n".join(body))
    builder.detect_functions["detects-add16-v"] = "wrong_add16"

    cmp32 = builder.named["cmp.l"]
    body = [
        "static void wrong_cmp32(struct cpu *c)",
        "{",
        "  SYNC(0x%08X);" % cmp32.entry,
        "  CHARGE(%d);" % builder.cost(cmp32.entry),
        "  {",
        "    uint32_t src = c->d[1];",
        "    uint32_t dst = c->d[0];",
        "    uint32_t result = dst - src;",
        "    m68k_flags_cmp32(c, src, dst, result);",
        "    c->x = c->c;",
        "  }",
        "  SYNC(0x%08X);" % (cmp32.entry + 2),
        "  CHARGE(112);",
        "  m68k_rts(c);",
        "  return;",
        "}",
    ]
    builder.extra_functions.append("\n".join(body))
    builder.add(HandCase("detects-cmp-x", cmp32.entry, "", detect=True))
    builder.detect_functions["detects-cmp-x"] = "wrong_cmp32"

    rts_case = builder.named["rts"]
    body = [
        "static void wrong_rts(struct cpu *c)",
        "{",
        "  SYNC(0x%08X);" % rts_case.entry,
        "  CHARGE(112);",
        "  c->pc = rd32(c->a[7]) & 0xFFFFFFu;",
        "  c->a[7] += 4;",
        "}",
    ]
    builder.extra_functions.append("\n".join(body))
    builder.add(HandCase("detects-rts-unmasked", rts_case.entry, "",
                         setup="setup_rts_high", detect=True))
    builder.detect_functions["detects-rts-unmasked"] = "wrong_rts"
    builder.setup["setup_rts_high"] = (
        "static void setup_rts_high(struct cpu *c)\n{\n"
        "  c->a[7] = 0x00FFF000u;\n"
        "  wr32(c->a[7], 0xFF123456u);\n}"
    )

    drop = builder.named["bsr-drop"]
    body = [
        "static int wrong_call_no_resume(struct cpu *c, m68k_fn *target,",
        "                                uint32_t ret)",
        "{",
        "  c->a[7] -= 4;",
        "  wr32(c->a[7], ret);",
        "  target(c);",
        "  return 1;",
        "}",
        "",
        "static void wrong_call_drop(struct cpu *c)",
        "{",
        "  SYNC(0x%08X);" % drop.entry,
        "  CHARGE(%d);" % builder.cost(drop.entry),
        "  if (!wrong_call_no_resume(c, fn_003020, 0x00002044u)) return;",
        "  SYNC(0x00002044);",
        "  CHARGE(28);",
        "  c->d[2] = 0x00000001u;",
        "  m68k_flags_move32(c, 0x00000001u);",
        "  SYNC(0x00002046);",
        "  CHARGE(112);",
        "  m68k_rts(c);",
        "  return;",
        "}",
    ]
    builder.extra_functions.append("\n".join(body))
    builder.add(HandCase("detects-call-resume", drop.entry, "", detect=True))
    builder.detect_functions["detects-call-resume"] = "wrong_call_drop"


def build(builder):
    for size in (1, 2, 4):
        suffix = SIZE_NAMES[size]
        add_simple(builder, "move.%s" % suffix,
                   move_code(size, 1, 0), move_body(size), "move", size=size)
    for size in (1, 2, 4):
        suffix = SIZE_NAMES[size]
        add_simple(builder, "add.%s" % suffix,
                   alu_code("add", size, 1, 0), arith_body("add", size),
                   "add", size=size)
    for size in (1, 2, 4):
        suffix = SIZE_NAMES[size]
        add_simple(builder, "sub.%s" % suffix,
                   alu_code("sub", size, 1, 0), arith_body("sub", size),
                   "sub", size=size)
    for size in (1, 2, 4):
        suffix = SIZE_NAMES[size]
        add_simple(builder, "cmp.%s" % suffix,
                   alu_code("cmp", size, 1, 0), arith_body("cmp", size),
                   "cmp", size=size)
    for op in ("and", "or", "eor"):
        for size in (1, 2, 4):
            suffix = SIZE_NAMES[size]
            code = eor_code(size, 1, 0) if op == "eor" else alu_code(op, size, 1, 0)
            add_simple(builder, "%s.%s" % (op, suffix), code,
                       logic_body(op, size), op, size=size)
    for cond in range(16):
        add_scc(builder, cond)
    for cond in range(2, 16):
        add_bcc(builder, cond)
    add_muldiv_cases(builder)
    add_rts(builder)
    add_call_cases(builder)
    add_segment_call_case(builder)
    add_detect_cases(builder)
    builder.rom.put(0x1F00, words(0x2F7C) + longs(0x1F20) + words(0x0002)
                    + words(0x4E73))
    builder.entry(0x1F00, "sync abandon handler")


def write_rom_and_db(builder):
    os.makedirs(BUILD, exist_ok=True)
    rom_path = os.path.join(BUILD, "rom.bin")
    with open(rom_path, "wb") as handle:
        handle.write(builder.rom.bytes())
    db_path = os.path.join(BUILD, "db")
    os.makedirs(db_path, exist_ok=True)
    with open(os.path.join(db_path, "entries.txt"), "w", encoding="utf-8",
              newline="\n") as handle:
        for addr in sorted(builder.entries):
            handle.write("%06X %s\n" % (addr, builder.entries[addr]))
    with open(os.path.join(db_path, "indirect.txt"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write("c 002140 003080\n")
        handle.write("j 002180 0030A0\n")
    with open(os.path.join(db_path, "names.json"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write('{"functions": {}, "ram": {}}\n')
    segment_path = None
    if builder.segment is not None:
        segment_path = os.path.join(BUILD, "segment.bin")
        with open(segment_path, "wb") as handle:
            handle.write(builder.segment)
    return rom_path, db_path, segment_path


def write_hand_cases(builder):
    lines = [
        '#include "gen.h"',
        '#include "m68k_hand.h"',
        "",
        '#include "hand_cases.h"',
        '#include "trap_log.h"',
        "",
        "#include <stdio.h>",
        "",
        "/* The game's trap report names c->insn_pc as the site; printing it",
        "   puts it in the stderr the trap checks compare. */",
        "static void print_trap_site(struct cpu *c, const char *line)",
        "{",
        "  (void)line;",
        '  fprintf(stderr, "trap site=%06X\\n", c->insn_pc & 0xFFFFFFu);',
        "}",
        "",
        "__attribute__((constructor)) static void install_trap_site_hook(void)",
        "{",
        "  m68k_trap_hook = print_trap_site;",
        "}",
        "",
    ]
    for case in builder.cases:
        if case.body:
            lines.append("static void hand_%06X(struct cpu *c)" % case.entry)
            lines.append("{")
            lines.extend("  " + line for line in case.body.splitlines())
            lines.append("}")
            lines.append("")
    for setup in sorted(builder.setup):
        lines.append(builder.setup[setup])
        lines.append("")
    for function in builder.extra_functions:
        lines.append(function)
        lines.append("")
    lines.append("const struct hand_case hand_cases[] = {")
    for case in builder.cases:
        if case.detect:
            hand = builder.detect_functions[case.name]
        else:
            hand = "hand_%06X" % case.entry
        setup = case.setup if case.setup else "NULL"
        lines.append('  { "%s", fn_%06X, %s, %s, %d },'
                     % (case.name, case.entry, hand, setup, 1 if case.detect else 0))
    lines.append("};")
    lines.append("const unsigned hand_cases_count = "
                 "sizeof hand_cases / sizeof hand_cases[0];")
    lines.append("")
    path = os.path.join(BUILD, "hand_cases.c")
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines))
    header = [
        "#ifndef HAND_CASES_H",
        "#define HAND_CASES_H",
        "",
        '#include "m68k.h"',
        "",
        "struct hand_case {",
        "  const char *name;",
        "  m68k_fn *translated;",
        "  m68k_fn *hand;",
        "  void (*setup)(struct cpu *c);",
        "  int detect;",
        "};",
        "",
        "extern const struct hand_case hand_cases[];",
        "extern const unsigned hand_cases_count;",
        "",
        "#endif",
        "",
    ]
    with open(os.path.join(BUILD, "hand_cases.h"), "w", encoding="utf-8",
              newline="\n") as handle:
        handle.write("\n".join(header))
    return path


def compile_header_probe():
    source = os.path.join(ROOT, "tests", "hand", "header_probe.c")
    for optimization in ("-O0", "-O2"):
        target = os.path.join(BUILD, "header_probe%s.o" % optimization[1:])
        command = ["clang", "-std=c11", optimization, "-Wall", "-Wextra",
                   "-Werror", "-Wno-#warnings", "-I" + PLATFORM,
                   "-o", target, "-c", source]
        result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
        if result.returncode != 0:
            raise RuntimeError("header probe %s failed:\n%s"
                               % (optimization, result.stderr.strip()))


def compile_test(optimization):
    sources = sorted(glob.glob(os.path.join(GEN, "gen_*.c")))
    sources = [path for path in sources if not path.endswith("gen_cycles.c")]
    sources.append(os.path.join(BUILD, "hand_cases.c"))
    sources.append(os.path.join(ROOT, "tests", "hand", "test_hand.c"))
    sources.append(os.path.join(PLATFORM, "m68k_rt.c"))
    sources.append(os.path.join(PLATFORM, "bus.c"))
    target = os.path.join(BUILD, "test_hand%s" % optimization[1:])
    command = [
        "clang", "-std=c11", optimization, "-g", "-Wall", "-Wextra", "-Werror",
        "-Wno-#warnings", "-Wno-unused-label", "-Wno-unused-variable",
        "-Wno-unused-but-set-variable",
        "-I" + PLATFORM, "-I" + GEN, "-I" + BUILD,
        "-o", target, *sources,
    ]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError("compile %s failed:\n%s" % (optimization,
                                                       result.stderr.strip()))
    return target


def run_program(binary, arguments, env=None):
    result = subprocess.run([binary, *arguments], capture_output=True, text=True,
                            cwd=BUILD, env=env)
    if result.stdout:
        sys.stdout.write(result.stdout)
    if result.stderr:
        sys.stderr.write(result.stderr)
    return result


def trap_checks(binary, builder):
    environment = dict(os.environ)
    environment.pop("RISTAR_UNKNOWN_LOG", None)
    failures = 0
    expectations = [("jsr-a0", "UNKNOWN TARGET DEAD00"),
                    ("jmp-a0", "UNKNOWN TARGET DEAD00")]
    for name in ("divu.w-site", "divs.w-site"):
        site = builder.named[name].entry + len(words(NOP))
        expectations.append((name, "TRAP pc=%06X: division by zero\ntrap site=%06X"
                             % (site, site)))
    for name, expected in expectations:
        outcomes = []
        for mode in ("translated", "hand"):
            result = subprocess.run(
                [binary, "--trap", name, mode], capture_output=True, text=True,
                cwd=BUILD, env=environment,
            )
            outcomes.append(result)
        translated, hand = outcomes
        if (translated.returncode != 3 or hand.returncode != 3
                or translated.stderr != hand.stderr
                or expected not in translated.stderr):
            print("not ok traps-%s: translated exit=%d stderr=%r hand exit=%d stderr=%r"
                  % (name, translated.returncode, translated.stderr.strip(),
                     hand.returncode, hand.stderr.strip()))
            failures += 1
        else:
            print("ok traps-%s %s" % (name, translated.stderr.strip()))
    return failures


def main():
    try:
        return run()
    except Exception as error:
        print("FAIL: check-hand-helpers %s: %s"
              % (type(error).__name__, error))
        return 1


def run():
    parser = argparse.ArgumentParser()
    parser.add_argument("--seed", type=int, default=20261209)
    args = parser.parse_args()

    if os.path.isdir(BUILD):
        shutil.rmtree(BUILD)
    os.makedirs(BUILD)

    builder = Builder()
    build(builder)
    rom_path, db_path, segment_path = write_rom_and_db(builder)
    translate_arguments = ["--rom", rom_path, "--db", db_path,
                           "--out", GEN, "--quiet"]
    if segment_path is not None:
        translate_arguments += ["--segment",
                                "FF9000:%s:ramcode:FF" % segment_path]
    translated = translator.main(translate_arguments)
    if translated != 0:
        print("FAIL: check-hand-helpers translation failed")
        return 1
    write_hand_cases(builder)
    try:
        compile_header_probe()
        binaries = [compile_test("-O0"), compile_test("-O2")]
    except RuntimeError as error:
        print("FAIL: check-hand-helpers %s" % error)
        return 1

    print("ok header-probe O0=clean O2=clean warnings=0")
    print("ok builds O0 O2")

    print("seed %d" % args.seed)
    print("states-per-case %d" % STATES)
    failures = 0
    for binary in binaries:
        result = run_program(binary, ["--seed", str(args.seed)])
        if result.returncode != 0:
            failures += 1
    failures += trap_checks(binaries[0], builder)
    if failures:
        print("FAIL: check-hand-helpers %d run(s) failed" % failures)
        return 1
    print("PASS: check-hand-helpers cases=%d states=%d seed=%d"
          % (len(builder.cases), STATES, args.seed))
    return 0


if __name__ == "__main__":
    sys.exit(main())
