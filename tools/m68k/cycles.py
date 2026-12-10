"""Base 68000 cycle cost of a decoded instruction.

The cost is computed from the instruction form with the M68000 user's manual
timing tables: an effective-address time table plus a per-instruction base.
The values are the reference emulator's (docs/hw/timing_spec_2.md 2.8); the
oracle's 65536-entry table must equal this one.  Where the time depends on
data the table holds the part that does not, and the translated code adds the
rest at run time:

  instruction              base
  Bcc/BRA                  10 (taken)
  BSR                      18
  DBcc                     12
  Scc Dn                   6 for ST, 4 for every other condition
  shifts by count          6 (.b/.w) / 8 (.l) register, 8 + EA memory
  MULU/MULS                38 + EA   (minimum)
  DIVU/DIVS                EA only; the divide time (spec 2.1/2.2) is added
                           at run time
  MOVEM                    8/12 + EA only; the per-register cost is added by
                           the translated code from the register mask
  BTST/BCHG/BCLR/BSET      fixed; on a data register BCHG/BCLR/BSET add 2
                           when the bit number mod 32 is 16..31 (spec 2.9)
  TAS                      4 register, 10 + EA memory
  CHK                      10 + EA
  TRAP/TRAPV/STOP/NOP      4, RESET 0
  RTE/RTS/RTR              20/16/20

Per-form rules that the tables below reproduce:
  - ADD/SUB/AND/OR .L into Dn cost 2 more with a register or immediate
    source (8, and 16 for #imm), as ADDA.L/SUBA.L do.
  - ANDI.L Dn costs 16 like ORI/SUBI/ADDI/EORI.L Dn; CMPI.L Dn costs 14.
    The reference charges 16 for ANDI.L; the User's Manual lists 14.
  - ORI/ANDI/SUBI/ADDI/EORI to memory are 12 + EA (.b/.w) and 20 + EA (.l),
    but CMPI to memory is 8 + EA and 12 + EA.
  - BCLR register forms cost 2 more than BCHG/BSET; memory forms do not.
  - ADDQ.W/SUBQ.W An cost 8 like the .l forms.
"""

import argparse
import os
import sys

try:
    from .decode import decode, format_insn
except ImportError:
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    from m68k.decode import decode, format_insn


_EA_TIME = {
    'dreg': (0, 0),
    'areg': (0, 0),
    'ind': (4, 8),
    'postinc': (4, 8),
    'predec': (6, 10),
    'disp': (8, 12),
    'index': (10, 14),
    'absw': (8, 12),
    'absl': (12, 16),
    'pcdisp': (8, 12),
    'pcindex': (10, 14),
    'imm': (4, 8),
}

_CONTROL_EA = {
    'ind': 4, 'disp': 8, 'index': 12, 'absw': 8, 'absl': 12,
    'pcdisp': 8, 'pcindex': 12,
}

_JUMP_EA = {
    'ind': 4, 'disp': 6, 'index': 10, 'absw': 6, 'absl': 8,
    'pcdisp': 6, 'pcindex': 10,
}

_MOVEM_EA = {
    'ind': 0, 'predec': 0, 'postinc': 0,
    'disp': 4, 'index': 6, 'absw': 4, 'absl': 8,
    'pcdisp': 4, 'pcindex': 6,
}


def _ea(operand, size):
    byte_word, long = _EA_TIME[operand.mode]
    return long if size == 4 else byte_word


def _register_base(size):
    return 6 if size == 4 else 4


def _memory_base(size):
    return 12 if size == 4 else 8


_SHORT_SOURCE = ('dreg', 'areg', 'imm')


def _er_alu(insn):
    if insn.dst.mode == 'dreg':
        extra = 0
        if insn.size == 4 and insn.op != 'cmp' and insn.src.mode in _SHORT_SOURCE:
            extra = 2
        return _register_base(insn.size) + _ea(insn.src, insn.size) + extra
    return _memory_base(insn.size) + _ea(insn.dst, insn.size)


def _eor(insn):
    if insn.dst.mode == 'dreg':
        return 8 if insn.size == 4 else 4
    return _memory_base(insn.size) + _ea(insn.dst, insn.size)


def _adda(insn):
    if insn.size == 4:
        extra = 2 if insn.src.mode in _SHORT_SOURCE else 0
        return 6 + _ea(insn.src, insn.size) + extra
    return 8 + _ea(insn.src, insn.size)


def _cmpa(insn):
    return 6 + _ea(insn.src, insn.size)


def _quick(insn):
    if insn.dst.mode == 'areg':
        return 8
    if insn.dst.mode == 'dreg':
        return 8 if insn.size == 4 else 4
    return _memory_base(insn.size) + _ea(insn.dst, insn.size)


def _extend(insn):
    if insn.src.mode == 'predec':
        return 30 if insn.size == 4 else 18
    return 8 if insn.size == 4 else 4


def _bcd(insn):
    return 18 if insn.src.mode == 'predec' else 6


def _rmw(insn):
    if insn.dst.mode == 'dreg':
        return _register_base(insn.size)
    return _memory_base(insn.size) + _ea(insn.dst, insn.size)


def _tst(insn):
    return 4 + _ea(insn.dst, insn.size)


def _tas(insn):
    if insn.dst.mode == 'dreg':
        return 4
    return 10 + _ea(insn.dst, 1)


def _nbcd(insn):
    if insn.dst.mode == 'dreg':
        return 6
    return 8 + _ea(insn.dst, 1)


def _bit(insn):
    static = insn.src.mode == 'imm'
    if insn.op == 'btst':
        base = 8 if static else 4
        if insn.dst.mode == 'dreg':
            return base + 2
        if insn.dst.mode == 'imm':
            return 10
        return base + _ea(insn.dst, 1)
    if insn.dst.mode == 'dreg':
        base = 10 if static else 6
        return base + 2 if insn.op == 'bclr' else base
    return (12 if static else 8) + _ea(insn.dst, 1)


def _shift(insn):
    if insn.src is None:
        return 8 + _ea(insn.dst, 2)
    return 8 if insn.size == 4 else 6


def _muldiv(insn):
    base = 38 if insn.op in ('mulu', 'muls') else 0
    return base + _ea(insn.src, 2)


def _movem(insn):
    if insn.extra.get('to_mem'):
        return 8 + _MOVEM_EA[insn.dst.mode]
    return 12 + _MOVEM_EA[insn.src.mode]


def _movep(insn):
    return 24 if insn.size == 4 else 16


def _lea(insn):
    return _CONTROL_EA[insn.src.mode]


def _pea(insn):
    return 8 + _CONTROL_EA[insn.src.mode]


def _jmp(insn):
    return 4 + _JUMP_EA[insn.src.mode]


def _jsr(insn):
    return 12 + _JUMP_EA[insn.src.mode]


def _scc(insn):
    if insn.dst.mode == 'dreg':
        return 6 if insn.cond == 0 else 4
    return 8 + _ea(insn.dst, 1)


def _move(insn):
    dst = 8 if insn.size == 4 else 4
    if insn.dst.mode != 'predec':
        dst = _ea(insn.dst, insn.size)
    return 4 + _ea(insn.src, insn.size) + dst


def _movea(insn):
    return 4 + _ea(insn.src, insn.size)


def _move_from_sr(insn):
    if insn.dst.mode == 'dreg':
        return 6
    return 8 + _ea(insn.dst, 2)


def _move_to_status(insn):
    return 12 + _ea(insn.src, 2)


def _immediate(insn):
    if insn.dst.mode == 'dreg':
        return 16 if insn.size == 4 else 8
    return (20 if insn.size == 4 else 12) + _ea(insn.dst, insn.size)


def _cmpi(insn):
    if insn.dst.mode == 'dreg':
        return 14 if insn.size == 4 else 8
    return (12 if insn.size == 4 else 8) + _ea(insn.dst, insn.size)


def _chk(insn):
    return 10 + _ea(insn.src, 2)


def _cmpm(insn):
    return 20 if insn.size == 4 else 12


def _constant(value):
    return lambda insn: value


_RULES = {
    'add': _er_alu, 'sub': _er_alu, 'and': _er_alu, 'or': _er_alu,
    'cmp': _er_alu, 'eor': _eor,
    'adda': _adda, 'suba': _adda, 'cmpa': _cmpa,
    'addq': _quick, 'subq': _quick,
    'addx': _extend, 'subx': _extend, 'abcd': _bcd, 'sbcd': _bcd,
    'cmpm': _cmpm,
    'neg': _rmw, 'negx': _rmw, 'not': _rmw, 'clr': _rmw,
    'tst': _tst, 'tas': _tas, 'nbcd': _nbcd,
    'btst': _bit, 'bchg': _bit, 'bclr': _bit, 'bset': _bit,
    'asl': _shift, 'asr': _shift, 'lsl': _shift, 'lsr': _shift,
    'rol': _shift, 'ror': _shift, 'roxl': _shift, 'roxr': _shift,
    'mulu': _muldiv, 'muls': _muldiv, 'divu': _muldiv, 'divs': _muldiv,
    'movem': _movem, 'movep': _movep,
    'lea': _lea, 'pea': _pea, 'jmp': _jmp, 'jsr': _jsr,
    'scc': _scc, 'move': _move, 'movea': _movea,
    'move_from_sr': _move_from_sr,
    'move_to_ccr': _move_to_status, 'move_to_sr': _move_to_status,
    'ori': _immediate, 'andi': _immediate, 'subi': _immediate,
    'addi': _immediate, 'eori': _immediate, 'cmpi': _cmpi,
    'chk': _chk,
    'swap': _constant(4), 'ext': _constant(4), 'moveq': _constant(4),
    'exg': _constant(6), 'move_usp': _constant(4),
    'ori_ccr': _constant(20), 'andi_ccr': _constant(20),
    'eori_ccr': _constant(20), 'ori_sr': _constant(20),
    'andi_sr': _constant(20), 'eori_sr': _constant(20),
    'bra': _constant(10), 'bcc': _constant(10), 'bsr': _constant(18),
    'dbcc': _constant(12),
    'link': _constant(16), 'unlk': _constant(12),
    'trap': _constant(4), 'trapv': _constant(4), 'nop': _constant(4),
    'stop': _constant(4), 'reset': _constant(0),
    'rte': _constant(20), 'rts': _constant(16), 'rtr': _constant(20),
}


def base_cost(insn):
    if insn.op == 'illegal':
        return 0
    return _RULES[insn.op](insn)


def _decode_word(word):
    rom = bytearray(2 + 32)
    rom[0] = word >> 8
    rom[1] = word & 0xFF
    return decode(rom, 0)


def opcode_table():
    table = bytearray(0x10000)
    for word in range(0x10000):
        table[word] = base_cost(_decode_word(word))
    return bytes(table)


def _check(path):
    with open(path, 'rb') as file:
        oracle = file.read()
    if len(oracle) != 0x10000:
        print(f'{path}: expected 65536 bytes, got {len(oracle)}')
        return 1
    ours = opcode_table()
    failures = {}
    mismatches = 0
    for word in range(0x10000):
        if ours[word] != oracle[word]:
            mismatches += 1
            insn = _decode_word(word)
            failures.setdefault(insn.op, []).append(
                (word, insn, ours[word], oracle[word])
            )
    print(f'entries=65536 mismatches={mismatches}')
    if mismatches:
        for op in sorted(failures, key=lambda name: (-len(failures[name]), name)):
            entries = failures[op]
            print(f'{op}: {len(entries)}')
            for word, insn, ours_cost, oracle_cost in entries[:3]:
                print(
                    f'  e.g. opcode {word:04X} {format_insn(insn)} '
                    f'ours={ours_cost} oracle={oracle_cost}'
                )
    return 0 if mismatches == 0 else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument('--out', metavar='FILE', help='write the 65536-byte table')
    group.add_argument('--check', metavar='ORACLE', help='compare with the oracle table')
    arguments = parser.parse_args()
    if arguments.out:
        table = opcode_table()
        directory = os.path.dirname(arguments.out)
        if directory:
            os.makedirs(directory, exist_ok=True)
        with open(arguments.out, 'wb') as file:
            file.write(table)
        return 0
    return _check(arguments.check)


if __name__ == '__main__':
    sys.exit(main())
