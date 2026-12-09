"""Z80 decoder: every documented instruction, and a clean refusal for the rest.

The decoder is the only place that reads instruction bytes.  Emitters consume
`Insn` objects and never look at the image again.

Documented means the instruction set of the Zilog Z80 CPU User Manual plus the
documented DD/FD/ED/CB forms.  Encodings the manual does not list (SLL, the
IXH/IXL register forms, ED 70/71/77/7F, the DDCB register-destination forms,
prefixes that a real Z80 would ignore) raise `Unsupported`; they are never
guessed at.
"""

from dataclasses import dataclass, replace


class Unsupported(Exception):
    def __init__(self, addr, reason):
        super().__init__("unsupported opcode at %04X: %s" % (addr, reason))
        self.addr = addr
        self.reason = reason


class Short(Exception):
    def __init__(self, addr):
        super().__init__("truncated instruction at %04X" % addr)
        self.addr = addr


@dataclass(frozen=True)
class Insn:
    addr: int
    length: int
    op: str
    prefix: str = ""
    dst: str = ""
    src: str = ""
    imm: int | None = None
    disp: int | None = None
    cond: str | None = None
    target: int | None = None
    bit: int | None = None
    cost: int = 0
    cost_taken: int | None = None
    cost_repeat: int | None = None
    m1: int = 1
    text: str = ""

    @property
    def next_addr(self):
        return (self.addr + self.length) & 0xFFFF

    @property
    def flow(self):
        if self.op in ("jp", "jr", "djnz"):
            if self.op == "jp" and self.cond is None:
                return "jump"
            return "cond"
        if self.op == "call":
            return "call" if self.cond is None else "condcall"
        if self.op == "ret":
            return "ret" if self.cond is None else "condret"
        if self.op in ("reti", "retn"):
            return "ret"
        if self.op == "rst":
            return "rst"
        if self.op == "halt":
            return "halt"
        return "next"


CONDITIONS = ("nz", "z", "nc", "c", "po", "pe", "p", "m")

R8 = ("b", "c", "d", "e", "h", "l", "(hl)", "a")
RP = ("bc", "de", "hl", "sp")

ALU = ("add", "adc", "sub", "sbc", "and", "xor", "or", "cp")
ROT = ("rlc", "rrc", "rl", "rr", "sla", "sra", None, "srl")
BLOCK = {
    0xA0: ("ldi", False, 1), 0xA1: ("cpi", False, 1),
    0xA2: ("ini", False, 1), 0xA3: ("outi", False, 1),
    0xA8: ("ldd", False, -1), 0xA9: ("cpd", False, -1),
    0xAA: ("ind", False, -1), 0xAB: ("outd", False, -1),
    0xB0: ("ldir", True, 1), 0xB1: ("cpir", True, 1),
    0xB2: ("inir", True, 1), 0xB3: ("otir", True, 1),
    0xB8: ("lddr", True, -1), 0xB9: ("cpdr", True, -1),
    0xBA: ("indr", True, -1), 0xBB: ("otdr", True, -1),
}

_ALU_NAMES = {name: name for name in ALU}
_ROT_NAMES = {name: name for name in ROT if name}


def _byte(data, addr, base):
    offset = (addr - base) & 0xFFFF
    if offset >= len(data):
        raise Short(addr)
    return data[offset]


def _word(data, addr, base):
    low = _byte(data, addr, base)
    high = _byte(data, addr + 1, base)
    return low | (high << 8)


def _signed(value):
    return value - 256 if value & 0x80 else value


def _operand(name, insn):
    if name in ("(ix+d)", "(iy+d)"):
        return "(%s%+d)" % (name[1:3], insn.disp)
    return name


def _text(insn):
    op, dst, src = insn.op, insn.dst, insn.src
    dst = _operand(dst, insn)
    src = _operand(src, insn)
    if op == "block":
        return dst
    if op in ("nop", "halt", "di", "ei", "exx", "ex_af", "daa", "cpl",
              "scf", "ccf", "neg", "rrd", "rld", "reti", "retn"):
        return op
    if op == "im":
        return "im %d" % insn.imm
    if op in ("rlca", "rrca", "rla", "rra"):
        return op
    if op == "ld":
        if src == "n":
            return "ld %s,0x%02X" % (dst, insn.imm)
        return "ld %s,%s" % (dst, src)
    if op == "ld16":
        return "ld %s,0x%04X" % (dst, insn.imm)
    if op == "ld16_mem":
        if dst == "(nn)":
            return "ld (0x%04X),%s" % (insn.imm, src)
        return "ld %s,(0x%04X)" % (dst, insn.imm)
    if op == "ld_mem_a":
        if dst == "(nn)":
            return "ld (0x%04X),%s" % (insn.imm, src)
        if src == "(nn)":
            return "ld %s,(0x%04X)" % (dst, insn.imm)
        return "ld %s,%s" % (dst, src)
    if op == "ld_sp_hl":
        return "ld sp,%s" % src
    if op == "ld_special":
        return "ld %s,%s" % (dst, src)
    if op in ("inc", "dec"):
        return "%s %s" % (op, dst)
    if op in ("inc16", "dec16"):
        return "%s %s" % (op[:-2], dst)
    if op == "add16":
        return "add %s,%s" % (dst, src)
    if op in _ALU_NAMES:
        if op in ("add", "adc", "sbc"):
            if src == "n":
                return "%s a,0x%02X" % (op, insn.imm)
            return "%s a,%s" % (op, src)
        if src == "n":
            return "%s 0x%02X" % (op, insn.imm)
        return "%s %s" % (op, src)
    if op in ("adc16", "sbc16"):
        return "%s hl,%s" % (op[:3], src)
    if op in _ROT_NAMES:
        return "%s %s" % (op, dst)
    if op in ("bit", "res", "set"):
        return "%s %d,%s" % (op, insn.bit, dst)
    if op == "jp":
        if insn.cond:
            return "jp %s,0x%04X" % (insn.cond, insn.target)
        if dst:
            return "jp %s" % dst
        return "jp 0x%04X" % insn.target
    if op == "jr":
        if insn.cond:
            return "jr %s,0x%04X" % (insn.cond, insn.target)
        return "jr 0x%04X" % insn.target
    if op == "djnz":
        return "djnz 0x%04X" % insn.target
    if op == "call":
        if insn.cond:
            return "call %s,0x%04X" % (insn.cond, insn.target)
        return "call 0x%04X" % insn.target
    if op == "ret":
        return "ret %s" % insn.cond if insn.cond else "ret"
    if op == "rst":
        return "rst 0x%02X" % insn.target
    if op in ("push", "pop"):
        return "%s %s" % (op, dst)
    if op == "ex":
        return "ex %s,%s" % (dst, src)
    if op == "in":
        if src == "(n)":
            return "in a,(0x%02X)" % insn.imm
        return "in %s,(c)" % dst
    if op == "out":
        if dst == "(n)":
            return "out (0x%02X),a" % insn.imm
        return "out (c),%s" % src
    return op


def _make(addr, length, op, m1=1, **kwargs):
    insn = Insn(addr=addr, length=length, op=op, m1=m1, **kwargs)
    return replace(insn, text=_text(insn))


def _decode_main(data, addr, base):
    b = _byte(data, addr, base)
    if b == 0x76:
        return _make(addr, 1, "halt", cost=4)
    if b < 0x40:
        kind = b & 7
        if kind == 0:
            if b == 0x00:
                return _make(addr, 1, "nop", cost=4)
            if b == 0x08:
                return _make(addr, 1, "ex_af", cost=4)
            if b == 0x10:
                disp = _signed(_byte(data, addr + 1, base))
                target = (addr + 2 + disp) & 0xFFFF
                return _make(addr, 2, "djnz", disp=disp, target=target,
                             cost=8, cost_taken=13)
            if b == 0x18:
                disp = _signed(_byte(data, addr + 1, base))
                target = (addr + 2 + disp) & 0xFFFF
                return _make(addr, 2, "jr", disp=disp, target=target, cost=12)
            cond = CONDITIONS[(b >> 3) & 3]
            disp = _signed(_byte(data, addr + 1, base))
            target = (addr + 2 + disp) & 0xFFFF
            return _make(addr, 2, "jr", cond=cond, disp=disp, target=target,
                         cost=7, cost_taken=12)
        if kind == 1:
            reg = RP[(b >> 4) & 3]
            if b & 0x0F == 0x01:
                return _make(addr, 3, "ld16", dst=reg,
                             imm=_word(data, addr + 1, base), cost=10)
            return _make(addr, 1, "add16", dst="hl", src=reg, cost=11)
        if kind == 2:
            if b == 0x02:
                return _make(addr, 1, "ld_mem_a", dst="(bc)", src="a", cost=7)
            if b == 0x12:
                return _make(addr, 1, "ld_mem_a", dst="(de)", src="a", cost=7)
            if b == 0x22:
                return _make(addr, 3, "ld16_mem", dst="(nn)", src="hl",
                             imm=_word(data, addr + 1, base), cost=16)
            if b == 0x32:
                return _make(addr, 3, "ld_mem_a", dst="(nn)", src="a",
                             imm=_word(data, addr + 1, base), cost=13)
            if b == 0x0A:
                return _make(addr, 1, "ld_mem_a", dst="a", src="(bc)", cost=7)
            if b == 0x1A:
                return _make(addr, 1, "ld_mem_a", dst="a", src="(de)", cost=7)
            if b == 0x2A:
                return _make(addr, 3, "ld16_mem", dst="hl", src="(nn)",
                             imm=_word(data, addr + 1, base), cost=16)
            return _make(addr, 3, "ld_mem_a", dst="a", src="(nn)",
                         imm=_word(data, addr + 1, base), cost=13)
        if kind == 3:
            reg = RP[(b >> 4) & 3]
            if b & 0x0F == 0x03:
                return _make(addr, 1, "inc16", dst=reg, cost=6)
            return _make(addr, 1, "dec16", dst=reg, cost=6)
        if kind == 4:
            reg = R8[(b >> 3) & 7]
            return _make(addr, 1, "inc", dst=reg,
                         cost=11 if reg == "(hl)" else 4)
        if kind == 5:
            reg = R8[(b >> 3) & 7]
            return _make(addr, 1, "dec", dst=reg,
                         cost=11 if reg == "(hl)" else 4)
        if kind == 6:
            reg = R8[(b >> 3) & 7]
            return _make(addr, 2, "ld", dst=reg, src="n",
                         imm=_byte(data, addr + 1, base),
                         cost=10 if reg == "(hl)" else 7)
        op = ("rlca", "rrca", "rla", "rra", "daa", "cpl", "scf", "ccf")[(b >> 3) & 7]
        return _make(addr, 1, op, cost=4)
    if b < 0x80:
        dst = R8[(b >> 3) & 7]
        src = R8[b & 7]
        return _make(addr, 1, "ld", dst=dst, src=src,
                     cost=7 if "(hl)" in (dst, src) else 4)
    if b < 0xC0:
        reg = R8[b & 7]
        return _make(addr, 1, ALU[(b >> 3) & 7], dst="a", src=reg,
                     cost=7 if reg == "(hl)" else 4)
    if b == 0xC3:
        target = _word(data, addr + 1, base)
        return _make(addr, 3, "jp", target=target, imm=target, cost=10)
    if b == 0xCD:
        target = _word(data, addr + 1, base)
        return _make(addr, 3, "call", target=target, imm=target, cost=17)
    if b == 0xC9:
        return _make(addr, 1, "ret", cost=10)
    if b == 0xD3:
        return _make(addr, 2, "out", dst="(n)", src="a",
                     imm=_byte(data, addr + 1, base), cost=11)
    if b == 0xD9:
        return _make(addr, 1, "exx", cost=4)
    if b == 0xDB:
        return _make(addr, 2, "in", dst="a", src="(n)",
                     imm=_byte(data, addr + 1, base), cost=11)
    if b == 0xE3:
        return _make(addr, 1, "ex", dst="(sp)", src="hl", cost=19)
    if b == 0xE9:
        return _make(addr, 1, "jp", dst="(hl)", cost=4)
    if b == 0xEB:
        return _make(addr, 1, "ex", dst="de", src="hl", cost=4)
    if b == 0xF3:
        return _make(addr, 1, "di", cost=4)
    if b == 0xF9:
        return _make(addr, 1, "ld_sp_hl", dst="sp", src="hl", cost=6)
    if b == 0xFB:
        return _make(addr, 1, "ei", cost=4)
    if b == 0xCB:
        return _decode_cb(data, addr, base)
    if b == 0xDD:
        return _decode_indexed(data, addr, base, "ix")
    if b == 0xED:
        return _decode_ed(data, addr, base)
    if b == 0xFD:
        return _decode_indexed(data, addr, base, "iy")
    cond = CONDITIONS[(b >> 3) & 7]
    group = b & 7
    if group == 0:
        return _make(addr, 1, "ret", cond=cond, cost=5, cost_taken=11)
    if group == 1:
        return _make(addr, 1, "pop", dst=("bc", "de", "hl", "af")[(b >> 4) & 3],
                     cost=10)
    if group == 2:
        target = _word(data, addr + 1, base)
        return _make(addr, 3, "jp", cond=cond, target=target, imm=target, cost=10)
    if group == 4:
        target = _word(data, addr + 1, base)
        return _make(addr, 3, "call", cond=cond, target=target, imm=target,
                     cost=10, cost_taken=17)
    if group == 5:
        return _make(addr, 1, "push", dst=("bc", "de", "hl", "af")[(b >> 4) & 3],
                     cost=11)
    if group == 6:
        return _make(addr, 2, ALU[(b >> 3) & 7], dst="a", src="n",
                     imm=_byte(data, addr + 1, base), cost=7)
    if group == 7:
        return _make(addr, 1, "rst", target=b & 0x38, cost=11)
    raise AssertionError("unhandled main opcode %02X" % b)


def _decode_cb(data, addr, base):
    opcode = _byte(data, addr + 1, base)
    reg = R8[opcode & 7]
    bit = (opcode >> 3) & 7
    group = opcode >> 6
    cost = 15 if reg == "(hl)" else 8
    if group == 0:
        name = ROT[bit]
        if name is None:
            raise Unsupported(addr, "CB SLL (undocumented)")
        return _make(addr, 2, name, dst=reg, cost=cost)
    if group == 1:
        return _make(addr, 2, "bit", dst=reg, bit=bit,
                     cost=12 if reg == "(hl)" else 8)
    if group == 2:
        return _make(addr, 2, "res", dst=reg, bit=bit, cost=cost)
    return _make(addr, 2, "set", dst=reg, bit=bit, cost=cost)


def _decode_ed(data, addr, base):
    opcode = _byte(data, addr + 1, base)
    if opcode in BLOCK:
        name, repeat, direction = BLOCK[opcode]
        return _make(addr, 2, "block", dst=name, imm=opcode, disp=direction,
                     cost=16, cost_repeat=21 if repeat else None)
    if opcode == 0x4D:
        return _make(addr, 2, "reti", cost=14)
    if opcode in (0x45, 0x55, 0x5D, 0x65, 0x6D, 0x75, 0x7D):
        return _make(addr, 2, "retn", cost=14)
    if opcode in (0x40, 0x48, 0x50, 0x58, 0x60, 0x68, 0x78):
        return _make(addr, 2, "in", dst=R8[(opcode >> 3) & 7], src="(c)", cost=12)
    if opcode in (0x41, 0x49, 0x51, 0x59, 0x61, 0x69, 0x79):
        return _make(addr, 2, "out", dst="(c)", src=R8[(opcode >> 3) & 7], cost=12)
    if opcode in (0x42, 0x52, 0x62, 0x72):
        reg = ("bc", "de", "hl", "sp")[(opcode >> 4) & 3]
        return _make(addr, 2, "sbc16", dst="hl", src=reg, cost=15)
    if opcode in (0x4A, 0x5A, 0x6A, 0x7A):
        reg = ("bc", "de", "hl", "sp")[(opcode >> 4) & 3]
        return _make(addr, 2, "adc16", dst="hl", src=reg, cost=15)
    if opcode in (0x4B, 0x5B, 0x6B, 0x7B):
        reg = ("bc", "de", "hl", "sp")[(opcode >> 4) & 3]
        return _make(addr, 4, "ld16_mem", dst=reg, src="(nn)",
                     imm=_word(data, addr + 2, base), cost=20)
    if opcode in (0x43, 0x53, 0x63, 0x73):
        reg = ("bc", "de", "hl", "sp")[(opcode >> 4) & 3]
        return _make(addr, 4, "ld16_mem", dst="(nn)", src=reg,
                     imm=_word(data, addr + 2, base), cost=20)
    if opcode in (0x44, 0x4C, 0x54, 0x5C, 0x64, 0x6C, 0x74, 0x7C):
        return _make(addr, 2, "neg", cost=8)
    if opcode in (0x46, 0x4E, 0x66, 0x6E):
        return _make(addr, 2, "im", imm=0, cost=8)
    if opcode in (0x56, 0x76):
        return _make(addr, 2, "im", imm=1, cost=8)
    if opcode in (0x5E, 0x7E):
        return _make(addr, 2, "im", imm=2, cost=8)
    if opcode == 0x47:
        return _make(addr, 2, "ld_special", dst="i", src="a", cost=9)
    if opcode == 0x4F:
        return _make(addr, 2, "ld_special", dst="r", src="a", cost=9)
    if opcode == 0x57:
        return _make(addr, 2, "ld_special", dst="a", src="i", cost=9)
    if opcode == 0x5F:
        return _make(addr, 2, "ld_special", dst="a", src="r", cost=9)
    if opcode == 0x67:
        return _make(addr, 2, "rrd", cost=18)
    if opcode == 0x6F:
        return _make(addr, 2, "rld", cost=18)
    raise Unsupported(addr, "ED %02X" % opcode)


_INDEXED = {
    0x09: ("add16", "bc", 2, 15),
    0x19: ("add16", "de", 2, 15),
    0x29: ("add16", "self", 2, 15),
    0x39: ("add16", "sp", 2, 15),
    0x21: ("ld16", None, 4, 14),
    0x22: ("ld16_mem_out", None, 4, 20),
    0x23: ("inc16", None, 2, 10),
    0x2A: ("ld16_mem_in", None, 4, 20),
    0x2B: ("dec16", None, 2, 10),
    0x34: ("inc_mem", None, 3, 23),
    0x35: ("dec_mem", None, 3, 23),
    0x36: ("ld_mem_n", None, 4, 19),
    0x46: ("ld_r_mem", "b", 3, 19),
    0x4E: ("ld_r_mem", "c", 3, 19),
    0x56: ("ld_r_mem", "d", 3, 19),
    0x5E: ("ld_r_mem", "e", 3, 19),
    0x66: ("ld_r_mem", "h", 3, 19),
    0x6E: ("ld_r_mem", "l", 3, 19),
    0x7E: ("ld_r_mem", "a", 3, 19),
    0x70: ("ld_mem_r", "b", 3, 19),
    0x71: ("ld_mem_r", "c", 3, 19),
    0x72: ("ld_mem_r", "d", 3, 19),
    0x73: ("ld_mem_r", "e", 3, 19),
    0x74: ("ld_mem_r", "h", 3, 19),
    0x75: ("ld_mem_r", "l", 3, 19),
    0x77: ("ld_mem_r", "a", 3, 19),
    0x86: ("alu_mem", "add", 3, 19),
    0x8E: ("alu_mem", "adc", 3, 19),
    0x96: ("alu_mem", "sub", 3, 19),
    0x9E: ("alu_mem", "sbc", 3, 19),
    0xA6: ("alu_mem", "and", 3, 19),
    0xAE: ("alu_mem", "xor", 3, 19),
    0xB6: ("alu_mem", "or", 3, 19),
    0xBE: ("alu_mem", "cp", 3, 19),
    0xE1: ("pop", None, 2, 14),
    0xE3: ("ex_sp", None, 2, 23),
    0xE5: ("push", None, 2, 15),
    0xE9: ("jp_reg", None, 2, 8),
    0xF9: ("ld_sp_reg", None, 2, 10),
}


def _decode_indexed(data, addr, base, reg):
    opcode = _byte(data, addr + 1, base)
    if opcode == 0xCB:
        return _decode_indexed_cb(data, addr, base, reg)
    if opcode in (0xDD, 0xED, 0xFD):
        raise Unsupported(addr, "%s prefix before another prefix" % reg)
    entry = _INDEXED.get(opcode)
    if entry is None:
        raise Unsupported(addr, "%s %02X" % (reg, opcode))
    kind, arg, length, cost = entry
    mem = "(%s+d)" % reg
    if kind == "add16":
        src = reg if arg == "self" else arg
        return _make(addr, length, "add16", dst=reg, src=src, cost=cost)
    if kind == "ld16":
        return _make(addr, length, "ld16", dst=reg,
                     imm=_word(data, addr + 2, base), cost=cost)
    if kind == "ld16_mem_out":
        return _make(addr, length, "ld16_mem", dst="(nn)", src=reg,
                     imm=_word(data, addr + 2, base), cost=cost)
    if kind == "ld16_mem_in":
        return _make(addr, length, "ld16_mem", dst=reg, src="(nn)",
                     imm=_word(data, addr + 2, base), cost=cost)
    if kind == "inc16":
        return _make(addr, length, "inc16", dst=reg, cost=cost)
    if kind == "dec16":
        return _make(addr, length, "dec16", dst=reg, cost=cost)
    if kind == "pop":
        return _make(addr, length, "pop", dst=reg, cost=cost)
    if kind == "push":
        return _make(addr, length, "push", dst=reg, cost=cost)
    if kind == "ex_sp":
        return _make(addr, length, "ex", dst="(sp)", src=reg, cost=cost)
    if kind == "jp_reg":
        return _make(addr, length, "jp", dst="(%s)" % reg, cost=cost)
    if kind == "ld_sp_reg":
        return _make(addr, length, "ld_sp_hl", dst="sp", src=reg, cost=cost)
    disp = _signed(_byte(data, addr + 2, base))
    if kind in ("inc_mem", "dec_mem"):
        return _make(addr, length, kind[:3], dst=mem, disp=disp, cost=cost)
    if kind == "ld_mem_n":
        return _make(addr, length, "ld", dst=mem, src="n",
                     disp=disp, imm=_byte(data, addr + 3, base), cost=cost)
    if kind == "ld_r_mem":
        return _make(addr, length, "ld", dst=arg, src=mem, disp=disp, cost=cost)
    if kind == "ld_mem_r":
        return _make(addr, length, "ld", dst=mem, src=arg, disp=disp, cost=cost)
    if kind == "alu_mem":
        return _make(addr, length, arg, dst="a", src=mem, disp=disp, cost=cost)
    raise AssertionError(kind)


def _decode_indexed_cb(data, addr, base, reg):
    disp = _signed(_byte(data, addr + 2, base))
    opcode = _byte(data, addr + 3, base)
    if opcode & 7 != 6:
        raise Unsupported(addr, "%s CB with register destination (undocumented)" % reg)
    bit = (opcode >> 3) & 7
    group = opcode >> 6
    mem = "(%s+d)" % reg
    if group == 0:
        name = ROT[bit]
        if name is None:
            raise Unsupported(addr, "%s CB SLL (undocumented)" % reg)
        return _make(addr, 4, name, dst=mem, disp=disp, cost=23)
    if group == 1:
        return _make(addr, 4, "bit", dst=mem, bit=bit, disp=disp, cost=20)
    if group == 2:
        return _make(addr, 4, "res", dst=mem, bit=bit, disp=disp, cost=23)
    return _make(addr, 4, "set", dst=mem, bit=bit, disp=disp, cost=23)


def decode(data, addr, base=0):
    """Decode the instruction at `addr`; data[0] is address `base`."""
    addr = addr & 0xFFFF
    insn = _decode_main(data, addr, base)
    if _byte(data, addr, base) in (0xCB, 0xDD, 0xED, 0xFD):
        insn = replace(insn, m1=2)
    return insn
