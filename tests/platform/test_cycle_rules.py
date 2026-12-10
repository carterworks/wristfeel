"""The translator's 68000 costs against docs/hw/timing_spec_2.md 2.1-2.9 and 3.8.

Run: ./dev -- python3 tests/platform/test_cycle_rules.py
"""

import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "tools"))

from m68k.cycles import base_cost  # noqa: E402
from m68k.decode import decode, format_insn  # noqa: E402
from m68k.emit import TestFlow, emit_insn  # noqa: E402
from m68k.program import ProgramFlow, extra_max_cycles  # noqa: E402
from m68k.families import load_families  # noqa: E402

load_families()


def insn_of(*words):
    return decode(struct.pack(">%dH" % len(words), *words) + bytes(16), 0)


# (encoding, spec 2.8 / 2.9 reference cycles)
TABLE_2_8 = [
    ((0xD03C, 0x0001), 8),          # add.b #imm,d0
    ((0xD07C, 0x0001), 8),          # add.w #imm,d0
    ((0xD081,), 8),                 # add.l d1,d0
    ((0xD089,), 8),                 # add.l a1,d0
    ((0xD0FC, 0x0001), 12),         # adda.w #imm,a0
    ((0xD1C1,), 8),                 # adda.l d1,a0
    ((0xD1C9,), 8),                 # adda.l a1,a0
    ((0x5248,), 8),                 # addq.w #1,a0
    ((0xC03C, 0x0001), 8),          # and.b #imm,d0
    ((0xC07C, 0x0001), 8),          # and.w #imm,d0
    ((0xC081,), 8),                 # and.l d1,d0
    ((0x0280, 0x0000, 0xFFFF), 16),  # andi.l #imm,d0
    ((0x0840, 0x0003), 10),         # bchg #3,d0
    ((0x0880, 0x0003), 12),         # bclr #3,d0
    ((0x08C0, 0x0003), 10),         # bset #3,d0
    ((0x033C, 0x0001), 10),         # btst d1,#imm
    ((0x803C, 0x0001), 8),          # or.b #imm,d0
    ((0x807C, 0x0001), 8),          # or.w #imm,d0
    ((0x8081,), 8),                 # or.l d1,d0
    ((0x903C, 0x0001), 8),          # sub.b #imm,d0
    ((0x907C, 0x0001), 8),          # sub.w #imm,d0
    ((0x9081,), 8),                 # sub.l d1,d0
    ((0x9089,), 8),                 # sub.l a1,d0
    ((0x90FC, 0x0001), 12),         # suba.w #imm,a0
    ((0x91C1,), 8),                 # suba.l d1,a0
    ((0x91C9,), 8),                 # suba.l a1,a0
    ((0x4AD0,), 14),                # tas (a0)
    ((0x4AD8,), 14),                # tas (a0)+
    ((0x4AE0,), 16),                # tas -(a0)
    ((0x4AE8, 0x0010), 18),         # tas d16(a0)
    ((0x4AF8, 0x1000), 18),         # tas abs.w
    ((0x4AF0, 0x0000), 20),         # tas d8(a0,d0)
    ((0x4AF9, 0x00FF, 0x0000), 22),  # tas abs.l
    ((0x0340,), 6),                 # bchg d1,d0
    ((0x0380,), 8),                 # bclr d1,d0
    ((0x03C0,), 6),                 # bset d1,d0
]

UNCHANGED = [
    ((0xD0BC, 0x0000, 0x0001), 16),  # add.l #imm,d0
    ((0xD090,), 14),                # add.l (a0),d0
    ((0xB081,), 6),                 # cmp.l d1,d0
    ((0x0C80, 0x0000, 0x0001), 14),  # cmpi.l #imm,d0
    ((0x0080, 0x0000, 0x0001), 16),  # ori.l #imm,d0
    ((0xD1FC, 0x0000, 0x0001), 16),  # adda.l #imm,a0
    ((0xD0C1,), 8),                 # adda.w d1,a0
    ((0x5348,), 8),                 # subq.w #1,a0
    ((0x5288,), 8),                 # addq.l #1,a0
    ((0x5240,), 4),                 # addq.w #1,d0
    ((0x4AC0,), 4),                 # tas d0
    ((0x08D0, 0x0003), 16),         # bset #3,(a0)
    ((0xC0FC, 0x0003), 42),         # mulu #imm,d0
    ((0xC1C1,), 38),                # muls d1,d0
]

# The divide time is added at run time; the table keeps the EA time (2.3).
DIVIDE_EA = [
    ((0x80C1,), 0), ((0x80D0,), 4), ((0x80E0,), 6), ((0x80E8, 0x0010), 8),
    ((0x80F9, 0x00FF, 0x0000), 12), ((0x80FC, 0x000C), 4),
    ((0x81C1,), 0), ((0x81D0,), 4), ((0x81E0,), 6), ((0x81E8, 0x0010), 8),
    ((0x81F9, 0x00FF, 0x0000), 12),
]


def emitted(words, flow=None):
    insn = insn_of(*words)
    return insn, "\n".join(emit_insn(insn, flow or TestFlow()))


class NoFunctionFlow(ProgramFlow):
    def __init__(self):
        pass

    def fallthrough(self, ctx):
        pass


def main():
    failures = []

    def check(condition, message):
        if not condition:
            failures.append(message)

    for words, expected in TABLE_2_8 + UNCHANGED + DIVIDE_EA:
        insn = insn_of(*words)
        cost = base_cost(insn)
        check(cost == expected, "%s: %d, expected %d" % (format_insn(insn), cost, expected))

    for words, extra in (((0x08C0, 0x000F), False), ((0x08C0, 0x0010), True),
                         ((0x0840, 0x001F), True), ((0x0880, 0x0030), True),
                         ((0x0880, 0x002F), False), ((0x08D0, 0x0010), False)):
        insn, text = emitted(words)
        has = "c->pending += (2) * 7;" in text
        check(has == extra, "%s: bit-number extra %s, expected %s"
              % (format_insn(insn), has, extra))
    insn, text = emitted((0x03C0,))
    check("c->pending += (" in text and ">> 16) != 0 ? 2u : 0u" in text,
          "bset d1,d0: no run-time bit-number extra")
    check(extra_max_cycles(insn) == 2, "bset d1,d0: extra bound")

    insn, text = emitted((0xC1C1,))
    check("m68k_muls_extra_cycles((uint16_t)" in text, "muls: no run-time helper")
    for words, helper, bound in (((0x80C1,), "m68k_divu_cycles", 136),
                                 ((0x81C1,), "m68k_divs_cycles", 156)):
        insn, text = emitted(words)
        check(helper in text, "%s: no %s" % (format_insn(insn), helper))
        check("m68k_refresh_skip" not in text, "%s: test flow emits a refresh skip"
              % format_insn(insn))
        check(extra_max_cycles(insn) == bound, "%s: extra bound" % format_insn(insn))

    flow = NoFunctionFlow()
    for words, wanted in (((0x48E7, 0xFFFE), "m68k_refresh_skip(c, 840);"),
                          ((0x4CDF, 0x7FFF), "m68k_refresh_skip(c, 840);"),
                          ((0x48A7, 0xFFFE), None),
                          ((0xE268,), "m68k_refresh_skip(c, 14 * count"),
                          ((0xE248,), None),
                          ((0x80C1,), "m68k_refresh_skip(c, 7 * divide_cycles")):
        insn, text = emitted(words, flow)
        if wanted is None:
            check("m68k_refresh_skip" not in text, "%s: unexpected refresh skip"
                  % format_insn(insn))
        else:
            check(wanted in text, "%s: missing %r" % (format_insn(insn), wanted))
    insn, text = emitted((0x80C1,), flow)
    check(text.count("m68k_refresh_skip") == 1, "divu: refresh skip outside the quotient path")
    insn, text = emitted((0x81C1,), flow)
    check(text.count("m68k_refresh_skip") == 1
          and text.index("m68k_refresh_skip") > text.index("c->v = 1;"),
          "divs: one refresh skip after the body, overflow path included")
    insn, text = emitted((0x4CDF, 0x0000), flow)
    check("m68k_refresh_skip(c, 0);" in text, "movem.l with no registers: no refresh skip test")

    for message in failures:
        print("NOT OK " + message)
    if failures:
        print("FAIL: test-cycle-rules %d failed" % len(failures))
        return 1
    print("PASS: test-cycle-rules")
    return 0


if __name__ == "__main__":
    sys.exit(main())
