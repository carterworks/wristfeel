"""Z80 instruction emitters: one decoded instruction becomes C statements.

The emitters never decode bytes and never read the image.  Every choice that
depends on the encoding is made here, at translation time.  Flag arithmetic and
the time model live in src/platform/z80.h and src/platform/z80_rt.c.
"""

from .decode import ALU, Insn

PAIRS = ("bc", "de", "hl", "sp", "af", "ix", "iy")
REG8 = ("a", "b", "c", "d", "e", "h", "l")


class EmitError(Exception):
    pass


class Ctx:
    def __init__(self, insn, flow, mutable):
        self.insn = insn
        self.flow = flow
        self.mutable = mutable
        self.lines = []
        self.count = 0

    def emit(self, line):
        self.lines.append("    " + line)

    def new(self, hint):
        name = "%s%d" % (hint, self.count)
        self.count += 1
        return name

    def finish(self, cost):
        self.flow.finish(self, cost)

    def jump(self, target, cost):
        self.flow.jump(self, target, cost)

    def cond_jump(self, cond, target, taken, not_taken, wz=None):
        self.flow.cond_jump(self, cond, target, taken, not_taken, wz)

    def branch_raw(self, expr, target, taken, not_taken, wz=None):
        self.flow.branch_raw(self, expr, target, taken, not_taken, wz)

    def call(self, target, ret, cost):
        self.flow.call(self, target, ret, cost)

    def cond_call(self, cond, target, ret, taken, not_taken):
        self.flow.cond_call(self, cond, target, ret, taken, not_taken)

    def ret(self, cost):
        self.flow.ret(self, cost)

    def cond_ret(self, cond, taken, not_taken):
        self.flow.cond_ret(self, cond, taken, not_taken)

    def rst(self, target, ret, cost):
        self.flow.rst(self, target, ret, cost)

    def jump_indirect(self, expr, cost):
        self.flow.jump_indirect(self, expr, cost)

    def halt(self, next_addr, cost):
        self.flow.halt(self, next_addr, cost)

    def repeat(self, condition, target, base, extra, wz=None):
        self.flow.repeat(self, condition, target, base, extra, wz)


def reg_lvalue(name):
    if name in REG8:
        return "z->" + name
    raise EmitError("not an 8-bit register: %s" % name)


def pair_expr(name):
    if name == "bc":
        return "z80_get_bc(z)"
    if name == "de":
        return "z80_get_de(z)"
    if name == "hl":
        return "z80_get_hl(z)"
    if name == "af":
        return "z80_get_af(z)"
    if name == "ix":
        return "z->ix"
    if name == "iy":
        return "z->iy"
    if name == "sp":
        return "z->sp"
    raise EmitError("not a register pair: %s" % name)


def set_pair(ctx, name, expr):
    if name == "ix":
        ctx.emit("z->ix = %s;" % expr)
    elif name == "iy":
        ctx.emit("z->iy = %s;" % expr)
    elif name == "sp":
        ctx.emit("z->sp = %s;" % expr)
    else:
        ctx.emit("z80_set_%s(z, %s);" % (name, expr))


def imm8_expr(ctx, offset):
    insn = ctx.insn
    addr = (insn.addr + offset) & 0xFFFF
    if addr in ctx.mutable:
        return "z80_read8(z, 0x%04X)" % addr
    return "0x%02X" % insn.imm


def imm16_expr(ctx, offset):
    insn = ctx.insn
    low = (insn.addr + offset) & 0xFFFF
    high = (low + 1) & 0xFFFF
    if low in ctx.mutable or high in ctx.mutable:
        return "(uint16_t)(z80_read8(z, 0x%04X) | (z80_read8(z, 0x%04X) << 8))" % (
            low, high)
    return "0x%04X" % insn.imm


def disp_expr(ctx, offset):
    insn = ctx.insn
    addr = (insn.addr + offset) & 0xFFFF
    if addr in ctx.mutable:
        return "(int8_t)z80_read8(z, 0x%04X)" % addr
    return "%d" % insn.disp


def ea_expr(ctx, name):
    insn = ctx.insn
    if name == "(hl)":
        return "z80_get_hl(z)"
    if name == "(bc)":
        return "z80_get_bc(z)"
    if name == "(de)":
        return "z80_get_de(z)"
    if name == "(ix+d)":
        return "(uint16_t)(z->ix + %s)" % disp_expr(ctx, 2)
    if name == "(iy+d)":
        return "(uint16_t)(z->iy + %s)" % disp_expr(ctx, 2)
    raise EmitError("not a memory operand: %s" % name)


def read_operand(ctx, name):
    if name in REG8:
        return reg_lvalue(name)
    if name == "n":
        return imm8_expr(ctx, 1)
    if name in ("(ix+d)", "(iy+d)"):
        addr = ctx.new("ea")
        ctx.emit("uint16_t %s = %s;" % (addr, ea_expr(ctx, name)))
        ctx.emit("z->wz = %s;" % addr)
        return "z80_read8(z, %s)" % addr
    return "z80_read8(z, %s)" % ea_expr(ctx, name)


def write_operand(ctx, name, value):
    if name in REG8:
        ctx.emit("%s = %s;" % (reg_lvalue(name), value))
        return
    if name in ("(ix+d)", "(iy+d)"):
        addr = ctx.new("ea")
        ctx.emit("uint16_t %s = %s;" % (addr, ea_expr(ctx, name)))
        ctx.emit("z->wz = %s;" % addr)
        ctx.emit("z80_write8(z, %s, %s);" % (addr, value))
        return
    ctx.emit("z80_write8(z, %s, %s);" % (ea_expr(ctx, name), value))


def _rmw(ctx, name, transform):
    if name in REG8:
        ctx.emit("%s = %s(z, %s);" % (reg_lvalue(name), transform,
                                      reg_lvalue(name)))
        return
    addr = ctx.new("ea")
    value = ctx.new("v")
    ctx.emit("uint16_t %s = %s;" % (addr, ea_expr(ctx, name)))
    if name in ("(ix+d)", "(iy+d)"):
        ctx.emit("z->wz = %s;" % addr)
    ctx.emit("uint8_t %s = z80_read8(z, %s);" % (value, addr))
    ctx.emit("z80_write8(z, %s, %s(z, %s));" % (addr, transform, value))


def emit_nop(ctx):
    ctx.finish(ctx.insn.cost)


def emit_halt(ctx):
    ctx.halt(ctx.insn.next_addr, ctx.insn.cost)


def emit_di(ctx):
    ctx.emit("z->iff1 = 0;")
    ctx.emit("z->iff2 = 0;")
    ctx.finish(ctx.insn.cost)


def emit_ei(ctx):
    ctx.emit("z->iff1 = 1;")
    ctx.emit("z->iff2 = 1;")
    ctx.emit("z->ei_delay = 1;")
    ctx.finish(ctx.insn.cost)


def emit_im(ctx):
    ctx.emit("z->im = %d;" % ctx.insn.imm)
    ctx.finish(ctx.insn.cost)


def emit_ex_af(ctx):
    ctx.emit("uint8_t t = z->a;")
    ctx.emit("z->a = z->a2;")
    ctx.emit("z->a2 = t;")
    ctx.emit("t = z->f;")
    ctx.emit("z->f = z->f2;")
    ctx.emit("z->f2 = t;")
    ctx.finish(ctx.insn.cost)


def emit_exx(ctx):
    for first, second in (("b", "b2"), ("c", "c2"), ("d", "d2"),
                          ("e", "e2"), ("h", "h2"), ("l", "l2")):
        ctx.emit("uint8_t t%s = z->%s;" % (first, first))
        ctx.emit("z->%s = z->%s;" % (first, second))
        ctx.emit("z->%s = t%s;" % (second, first))
    ctx.finish(ctx.insn.cost)


def emit_ld(ctx):
    insn = ctx.insn
    if insn.src == "n":
        write_operand(ctx, insn.dst, imm8_expr(ctx, 1 if insn.dst not in
                                               ("(ix+d)", "(iy+d)") else 3))
    else:
        write_operand(ctx, insn.dst, read_operand(ctx, insn.src))
    ctx.finish(insn.cost)


def emit_ld16(ctx):
    set_pair(ctx, ctx.insn.dst, imm16_expr(ctx, ctx.insn.length - 2))
    ctx.finish(ctx.insn.cost)


def emit_ld16_mem(ctx):
    insn = ctx.insn
    addr = ctx.new("addr")
    ctx.emit("uint16_t %s = %s;" % (addr,
                                    imm16_expr(ctx, insn.length - 2)))
    if insn.dst == "(nn)":
        value = pair_expr(insn.src)
        ctx.emit("z80_write16(z, %s, %s);" % (addr, value))
    else:
        set_pair(ctx, insn.dst, "z80_read16(z, %s)" % addr)
    ctx.emit("z->wz = (uint16_t)(%s + 1);" % addr)
    ctx.finish(insn.cost)


def emit_ld_mem_a(ctx):
    insn = ctx.insn
    if insn.src in ("(bc)", "(de)"):
        pair = "z80_get_bc(z)" if insn.src == "(bc)" else "z80_get_de(z)"
        addr = ctx.new("addr")
        ctx.emit("uint16_t %s = %s;" % (addr, pair))
        ctx.emit("%s = z80_read8(z, %s);" % (reg_lvalue(insn.dst), addr))
        ctx.emit("z->wz = (uint16_t)(%s + 1);" % addr)
    elif insn.dst in ("(bc)", "(de)"):
        pair = "z80_get_bc(z)" if insn.dst == "(bc)" else "z80_get_de(z)"
        ctx.emit("z->wz = (uint16_t)((z->a << 8) | ((%s + 1) & 0xFF));"
                 % pair)
        ctx.emit("z80_write8(z, %s, z->a);" % pair)
    elif insn.dst == "(nn)":
        addr = ctx.new("addr")
        ctx.emit("uint16_t %s = %s;" % (addr,
                                        imm16_expr(ctx, insn.length - 2)))
        ctx.emit("z80_write8(z, %s, z->a);" % addr)
        ctx.emit("z->wz = (uint16_t)((z->a << 8) | ((%s + 1) & 0xFF));"
                 % addr)
    else:
        addr = ctx.new("addr")
        ctx.emit("uint16_t %s = %s;" % (addr,
                                        imm16_expr(ctx, insn.length - 2)))
        ctx.emit("%s = z80_read8(z, %s);" % (reg_lvalue(insn.dst), addr))
        ctx.emit("z->wz = (uint16_t)(%s + 1);" % addr)
    ctx.finish(insn.cost)


def emit_ld_sp_hl(ctx):
    ctx.emit("z->sp = %s;" % pair_expr(ctx.insn.src))
    ctx.finish(ctx.insn.cost)


def emit_ld_special(ctx):
    insn = ctx.insn
    if insn.dst == "i":
        ctx.emit("z->i = z->a;")
    elif insn.dst == "r":
        ctx.emit("z->r = z->a;")
    elif insn.src == "i":
        ctx.emit("z->a = z->i;")
        ctx.emit("z->f = (uint8_t)((z->f & Z80_CF) | z80_szxy(z->a) | "
                 "(z->iff2 ? Z80_PF : 0));")
    else:
        ctx.emit("z->a = z->r;")
        ctx.emit("z->f = (uint8_t)((z->f & Z80_CF) | z80_szxy(z->a) | "
                 "(z->iff2 ? Z80_PF : 0));")
    ctx.finish(ctx.insn.cost)


def emit_inc(ctx):
    _rmw(ctx, ctx.insn.dst, "z80_inc8")
    ctx.finish(ctx.insn.cost)


def emit_dec(ctx):
    _rmw(ctx, ctx.insn.dst, "z80_dec8")
    ctx.finish(ctx.insn.cost)


def emit_inc16(ctx):
    set_pair(ctx, ctx.insn.dst, "(uint16_t)(%s + 1)" % pair_expr(ctx.insn.dst))
    ctx.finish(ctx.insn.cost)


def emit_dec16(ctx):
    set_pair(ctx, ctx.insn.dst, "(uint16_t)(%s - 1)" % pair_expr(ctx.insn.dst))
    ctx.finish(ctx.insn.cost)


def emit_add16(ctx):
    insn = ctx.insn
    value = ctx.new("v")
    ctx.emit("uint16_t %s = %s;" % (value, pair_expr(insn.dst)))
    set_pair(ctx, insn.dst, "z80_add16(z, %s, %s)" % (
        value, pair_expr(insn.src)))
    ctx.emit("z->wz = (uint16_t)(%s + 1);" % value)
    ctx.finish(insn.cost)


def emit_adc16(ctx):
    value = ctx.new("v")
    ctx.emit("uint16_t %s = z80_get_hl(z);" % value)
    ctx.emit("z80_set_hl(z, z80_adc16(z, %s, %s));"
             % (value, pair_expr(ctx.insn.src)))
    ctx.emit("z->wz = (uint16_t)(%s + 1);" % value)
    ctx.finish(ctx.insn.cost)


def emit_sbc16(ctx):
    value = ctx.new("v")
    ctx.emit("uint16_t %s = z80_get_hl(z);" % value)
    ctx.emit("z80_set_hl(z, z80_sbc16(z, %s, %s));"
             % (value, pair_expr(ctx.insn.src)))
    ctx.emit("z->wz = (uint16_t)(%s + 1);" % value)
    ctx.finish(ctx.insn.cost)


_ALU_HELPERS = {
    "add": "z80_add8(z, z->a, %s, 0)",
    "adc": "z80_add8(z, z->a, %s, z->f & Z80_CF)",
    "sub": "z80_sub8(z, z->a, %s, 0)",
    "sbc": "z80_sub8(z, z->a, %s, z->f & Z80_CF)",
    "and": "z80_and8(z, z->a, %s)",
    "xor": "z80_xor8(z, z->a, %s)",
    "or": "z80_or8(z, z->a, %s)",
}


def emit_alu(ctx):
    insn = ctx.insn
    value = read_operand(ctx, insn.src)
    if insn.op == "cp":
        ctx.emit("z80_cp8(z, z->a, %s);" % value)
    else:
        ctx.emit("z->a = %s;" % (_ALU_HELPERS[insn.op] % value))
    ctx.finish(insn.cost)


def emit_rot(ctx):
    ctx.emit("z80_%s(z);" % ctx.insn.op)
    ctx.finish(ctx.insn.cost)


def emit_cb_rot(ctx):
    _rmw(ctx, ctx.insn.dst, "z80_" + ctx.insn.op)
    ctx.finish(ctx.insn.cost)


def emit_bit(ctx):
    insn = ctx.insn
    if insn.dst in ("(ix+d)", "(iy+d)"):
        addr = ctx.new("ea")
        value = ctx.new("v")
        ctx.emit("uint16_t %s = %s;" % (addr, ea_expr(ctx, insn.dst)))
        ctx.emit("z->wz = %s;" % addr)
        ctx.emit("uint8_t %s = z80_read8(z, %s);" % (value, addr))
        ctx.emit("z80_bit(z, %s, %d, (uint8_t)(%s >> 8));"
                 % (value, insn.bit, addr))
    elif insn.dst == "(hl)":
        ctx.emit("uint8_t v = z80_read8(z, z80_get_hl(z));")
        ctx.emit("z80_bit(z, v, %d, (uint8_t)(z->wz >> 8));" % insn.bit)
    else:
        name = reg_lvalue(insn.dst)
        ctx.emit("z80_bit(z, %s, %d, %s);" % (name, insn.bit, name))
    ctx.finish(insn.cost)


def emit_res(ctx):
    insn = ctx.insn
    _rmw_mask(ctx, insn.dst, "&", "~(1u << %d)" % insn.bit)
    ctx.finish(insn.cost)


def emit_set(ctx):
    insn = ctx.insn
    _rmw_mask(ctx, insn.dst, "|", "(1u << %d)" % insn.bit)
    ctx.finish(insn.cost)


def _rmw_mask(ctx, name, op, mask):
    if name in REG8:
        ctx.emit("%s = (uint8_t)(%s %s %s);" % (reg_lvalue(name),
                                                reg_lvalue(name), op, mask))
        return
    addr = ctx.new("ea")
    value = ctx.new("v")
    ctx.emit("uint16_t %s = %s;" % (addr, ea_expr(ctx, name)))
    if name in ("(ix+d)", "(iy+d)"):
        ctx.emit("z->wz = %s;" % addr)
    ctx.emit("uint8_t %s = z80_read8(z, %s);" % (value, addr))
    ctx.emit("z80_write8(z, %s, (uint8_t)(%s %s %s));" % (addr, value, op, mask))


def emit_jp(ctx):
    insn = ctx.insn
    if insn.cond:
        ctx.emit("z->wz = 0x%04X;" % insn.target)
        ctx.cond_jump(insn.cond, insn.target, insn.cost, insn.cost)
    elif insn.dst == "(hl)":
        ctx.jump_indirect("z80_get_hl(z)", 4)
    elif insn.dst == "(ix)":
        ctx.jump_indirect("z->ix", 8)
    elif insn.dst == "(iy)":
        ctx.jump_indirect("z->iy", 8)
    else:
        ctx.emit("z->wz = 0x%04X;" % insn.target)
        ctx.jump(insn.target, 10)


def emit_jr(ctx):
    insn = ctx.insn
    if insn.cond:
        ctx.cond_jump(insn.cond, insn.target, insn.cost_taken, insn.cost,
                      wz=insn.target)
    else:
        ctx.emit("z->wz = 0x%04X;" % insn.target)
        ctx.jump(insn.target, insn.cost)


def emit_djnz(ctx):
    insn = ctx.insn
    ctx.emit("z->b--;")
    ctx.branch_raw("z->b != 0", insn.target, insn.cost_taken, insn.cost,
                   wz=insn.target)


def emit_call(ctx):
    insn = ctx.insn
    ctx.emit("z->wz = 0x%04X;" % insn.target)
    if insn.cond:
        ctx.cond_call(insn.cond, insn.target, insn.next_addr,
                      insn.cost_taken, insn.cost)
    else:
        ctx.call(insn.target, insn.next_addr, insn.cost)


def emit_ret(ctx):
    insn = ctx.insn
    if insn.cond:
        ctx.cond_ret(insn.cond, insn.cost_taken, insn.cost)
    else:
        ctx.ret(insn.cost)


def emit_reti(ctx):
    ctx.emit("z->iff1 = z->iff2;")
    ctx.ret(ctx.insn.cost)


def emit_rst(ctx):
    ctx.emit("z->wz = 0x%04X;" % ctx.insn.target)
    ctx.rst(ctx.insn.target, ctx.insn.next_addr, ctx.insn.cost)


def emit_push(ctx):
    ctx.emit("z80_push16(z, %s);" % pair_expr(ctx.insn.dst))
    ctx.finish(ctx.insn.cost)


def emit_pop(ctx):
    set_pair(ctx, ctx.insn.dst, "z80_pop16(z)")
    ctx.finish(ctx.insn.cost)


def emit_ex(ctx):
    insn = ctx.insn
    if insn.dst == "(sp)":
        addr = ctx.new("sp")
        value = ctx.new("v")
        ctx.emit("uint16_t %s = z->sp;" % addr)
        ctx.emit("uint16_t %s = z80_read16(z, %s);" % (value, addr))
        ctx.emit("z80_write16(z, %s, %s);" % (addr, pair_expr(insn.src)))
        set_pair(ctx, insn.src, value)
        ctx.emit("z->wz = %s;" % value)
    else:
        first = pair_expr(insn.dst)
        second = pair_expr(insn.src)
        ctx.emit("uint16_t t = %s;" % first)
        set_pair(ctx, insn.dst, second)
        set_pair(ctx, insn.src, "t")
    ctx.finish(insn.cost)


def emit_in(ctx):
    insn = ctx.insn
    port = ctx.new("port")
    if insn.src == "(n)":
        ctx.emit("uint16_t %s = (uint16_t)((z->a << 8) | %s);"
                 % (port, imm8_expr(ctx, 1)))
        ctx.emit("z->a = z80_in(z, %s);" % port)
    else:
        ctx.emit("uint16_t %s = z80_get_bc(z);" % port)
        ctx.emit("%s = z80_in8(z, z80_in(z, %s));"
                 % (reg_lvalue(insn.dst), port))
    ctx.emit("z->wz = (uint16_t)(%s + 1);" % port)
    ctx.finish(insn.cost)


def emit_out(ctx):
    insn = ctx.insn
    port = ctx.new("port")
    if insn.dst == "(n)":
        ctx.emit("uint16_t %s = (uint16_t)((z->a << 8) | %s);"
                 % (port, imm8_expr(ctx, 1)))
        ctx.emit("z80_out(z, %s, z->a);" % port)
        ctx.emit("z->wz = (uint16_t)((z->a << 8) | ((%s + 1) & 0xFF));"
                 % port)
    else:
        ctx.emit("uint16_t %s = z80_get_bc(z);" % port)
        ctx.emit("z80_out(z, %s, %s);" % (port, reg_lvalue(insn.src)))
        ctx.emit("z->wz = (uint16_t)(%s + 1);" % port)
    ctx.finish(insn.cost)


def emit_neg(ctx):
    ctx.emit("z->a = z80_neg8(z, z->a);")
    ctx.finish(ctx.insn.cost)


def emit_rrd(ctx):
    ctx.emit("z80_rrd(z, z80_get_hl(z));")
    ctx.emit("z->wz = (uint16_t)(z80_get_hl(z) + 1);")
    ctx.finish(ctx.insn.cost)


def emit_rld(ctx):
    ctx.emit("z80_rld(z, z80_get_hl(z));")
    ctx.emit("z->wz = (uint16_t)(z80_get_hl(z) + 1);")
    ctx.finish(ctx.insn.cost)


_BLOCK_BASE = {
    "ldir": "ldi", "lddr": "ldd", "cpir": "cpi", "cpdr": "cpd",
    "inir": "ini", "indr": "ind", "otir": "outi", "otdr": "outd",
}


def _block_step(ctx, name, direction):
    name = _BLOCK_BASE.get(name, name)
    hl = ctx.new("hl")
    de = ctx.new("de")
    value = ctx.new("v")
    if name in ("ldi", "ldd"):
        ctx.emit("uint16_t %s = z80_get_hl(z);" % hl)
        ctx.emit("uint16_t %s = z80_get_de(z);" % de)
        ctx.emit("uint8_t %s = z80_read8(z, %s);" % (value, hl))
        ctx.emit("z80_write8(z, %s, %s);" % (de, value))
        ctx.emit("z80_set_hl(z, (uint16_t)(%s + %d));" % (hl, direction))
        ctx.emit("z80_set_de(z, (uint16_t)(%s + %d));" % (de, direction))
        ctx.emit("z80_set_bc(z, (uint16_t)(z80_get_bc(z) - 1));")
        ctx.emit("z80_ldi_flags(z, %s, z80_get_bc(z));" % value)
        return "z80_get_bc(z) != 0"
    if name in ("cpi", "cpd"):
        ctx.emit("uint16_t %s = z80_get_hl(z);" % hl)
        ctx.emit("uint8_t %s = z80_read8(z, %s);" % (value, hl))
        ctx.emit("z80_set_hl(z, (uint16_t)(%s + %d));" % (hl, direction))
        ctx.emit("z80_set_bc(z, (uint16_t)(z80_get_bc(z) - 1));")
        ctx.emit("z80_cpi_flags(z, %s, z80_get_bc(z));" % value)
        ctx.emit("z->wz = (uint16_t)(z->wz + %d);" % direction)
        return "!(z->f & Z80_ZF) && z80_get_bc(z) != 0"
    if name in ("ini", "ind"):
        ctx.emit("uint8_t %s = z80_in(z, z80_get_bc(z));" % value)
        ctx.emit("z80_write8(z, z80_get_hl(z), %s);" % value)
        ctx.emit("z->wz = (uint16_t)(z80_get_bc(z) + %d);" % direction)
        ctx.emit("z->b--;")
        ctx.emit("z80_set_hl(z, (uint16_t)(z80_get_hl(z) + %d));" % direction)
        ctx.emit("z80_io_flags(z, %s, z->b, (uint8_t)(z->c + %d));"
                 % (value, direction))
        return "z->b != 0"
    if name in ("outi", "outd"):
        ctx.emit("uint16_t %s = z80_get_hl(z);" % hl)
        ctx.emit("uint8_t %s = z80_read8(z, %s);" % (value, hl))
        ctx.emit("z->b--;")
        ctx.emit("z80_out(z, z80_get_bc(z), %s);" % value)
        ctx.emit("z->wz = (uint16_t)(z80_get_bc(z) + %d);" % direction)
        ctx.emit("z80_set_hl(z, (uint16_t)(%s + %d));" % (hl, direction))
        ctx.emit("z80_io_flags(z, %s, z->b, (uint8_t)z80_get_hl(z));"
                 % value)
        return "z->b != 0"
    raise EmitError("unknown block instruction %s" % name)


def emit_block(ctx):
    insn = ctx.insn
    repeat = insn.cost_repeat is not None
    condition = _block_step(ctx, insn.dst, insn.disp)
    if repeat:
        ctx.repeat(condition, insn.addr, insn.cost,
                   insn.cost_repeat - insn.cost, wz=(insn.addr + 1) & 0xFFFF)
    else:
        ctx.finish(insn.cost)


_HANDLERS = {
    "nop": emit_nop,
    "halt": emit_halt,
    "di": emit_di,
    "ei": emit_ei,
    "im": emit_im,
    "ex_af": emit_ex_af,
    "exx": emit_exx,
    "ld": emit_ld,
    "ld16": emit_ld16,
    "ld16_mem": emit_ld16_mem,
    "ld_mem_a": emit_ld_mem_a,
    "ld_sp_hl": emit_ld_sp_hl,
    "ld_special": emit_ld_special,
    "inc": emit_inc,
    "dec": emit_dec,
    "inc16": emit_inc16,
    "dec16": emit_dec16,
    "add16": emit_add16,
    "adc16": emit_adc16,
    "sbc16": emit_sbc16,
    "rlca": emit_rot,
    "rrca": emit_rot,
    "rla": emit_rot,
    "rra": emit_rot,
    "rlc": emit_cb_rot,
    "rrc": emit_cb_rot,
    "rl": emit_cb_rot,
    "rr": emit_cb_rot,
    "sla": emit_cb_rot,
    "sra": emit_cb_rot,
    "srl": emit_cb_rot,
    "bit": emit_bit,
    "res": emit_res,
    "set": emit_set,
    "jp": emit_jp,
    "jr": emit_jr,
    "djnz": emit_djnz,
    "call": emit_call,
    "ret": emit_ret,
    "reti": emit_reti,
    "retn": emit_reti,
    "rst": emit_rst,
    "push": emit_push,
    "pop": emit_pop,
    "ex": emit_ex,
    "in": emit_in,
    "out": emit_out,
    "neg": emit_neg,
    "rrd": emit_rrd,
    "rld": emit_rld,
    "block": emit_block,
    "daa": lambda ctx: (ctx.emit("z80_daa(z);"),
                        ctx.finish(ctx.insn.cost)),
    "cpl": lambda ctx: (ctx.emit("z->a = (uint8_t)~z->a;"),
                        ctx.emit("z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | "
                                 "Z80_PF | Z80_CF)) | (z->a & (Z80_XF | Z80_YF)) | "
                                 "Z80_HF | Z80_NF);"),
                        ctx.finish(ctx.insn.cost)),
    "scf": lambda ctx: (ctx.emit("z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | "
                                 "Z80_PF)) | ((z->f | z->a) & (Z80_XF | Z80_YF)) | "
                                 "Z80_CF);"),
                        ctx.finish(ctx.insn.cost)),
    "ccf": lambda ctx: (ctx.emit("uint8_t c = z->f & Z80_CF;"),
                        ctx.emit("z->f = (uint8_t)((z->f & (Z80_SF | Z80_ZF | "
                                 "Z80_PF)) | ((z->f | z->a) & (Z80_XF | Z80_YF)) | "
                                 "(c ? Z80_HF : Z80_CF));"),
                        ctx.finish(ctx.insn.cost)),
}
for _name in ALU:
    _HANDLERS[_name] = emit_alu


def emit_instruction(insn, flow, mutable):
    handler = _HANDLERS.get(insn.op)
    if handler is None:
        raise EmitError("no emitter for %s" % insn.op)
    ctx = Ctx(insn, flow, mutable)
    ctx.emit("z80_inc_r(z, %d);" % insn.m1)
    handler(ctx)
    return ctx.lines


def operand_byte_offsets(insn):
    """Offsets of operand bytes a self-modifying write may change."""
    op = insn.op
    offsets = {}
    if op == "ld":
        if insn.src == "n":
            if insn.dst in ("(ix+d)", "(iy+d)"):
                offsets[2] = "disp"
                offsets[3] = "imm"
            else:
                offsets[1] = "imm"
        elif insn.src in ("(ix+d)", "(iy+d)"):
            offsets[2] = "disp"
        elif insn.dst in ("(ix+d)", "(iy+d)"):
            offsets[2] = "disp"
    elif op == "ld16":
        offsets[insn.length - 2] = "imm"
        offsets[insn.length - 1] = "imm"
    elif op in ("ld16_mem",):
        offsets[insn.length - 2] = "imm"
        offsets[insn.length - 1] = "imm"
    elif op == "ld_mem_a":
        if "(nn)" in (insn.dst, insn.src):
            offsets[insn.length - 2] = "imm"
            offsets[insn.length - 1] = "imm"
    elif op in ("inc", "dec") and insn.dst in ("(ix+d)", "(iy+d)"):
        offsets[2] = "disp"
    elif op in ALU and insn.src in ("(ix+d)", "(iy+d)"):
        offsets[2] = "disp"
    elif op in ALU and insn.src == "n":
        offsets[1] = "imm"
    elif op in ("in", "out"):
        offsets[1] = "imm"
    elif op in ("jp", "call") and insn.dst == "" and insn.cond is None:
        offsets[1] = "imm"
        offsets[2] = "imm"
    elif op in ("jp", "call") and insn.cond is not None:
        offsets[1] = "imm"
        offsets[2] = "imm"
    elif op in ("jr", "djnz"):
        offsets[1] = "disp"
    elif op in ("bit", "res", "set") and insn.dst in ("(ix+d)", "(iy+d)"):
        offsets[2] = "disp"
    elif op in ("rlc", "rrc", "rl", "rr", "sla", "sra", "srl") and \
            insn.dst in ("(ix+d)", "(iy+d)"):
        offsets[2] = "disp"
    return offsets
