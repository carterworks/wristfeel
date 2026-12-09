import struct

from ..emit import ea_read, ea_write, materialize, materialize_expression, op
from . import coverage_cases, decode_bytes, decode_encoding


# The native game treats every 68000 exception as a loud stop, and any
# instruction whose only behaviour is such a stop cannot be compared with the
# oracle.
ALWAYS_TRAPS = ("trap", "stop", "reset", "illegal")


def cases(rng):
    seen = set()
    trapped = frozenset(ALWAYS_TRAPS)
    for data in coverage_cases("system", rng):
        if data in seen or decode_bytes(data).op in trapped:
            continue
        seen.add(data)
        yield data
    for data in _extra_cases():
        if data in seen:
            continue
        seen.add(data)
        yield data


def _apply_sr(ctx, sr):
    ctx.emit(f"m68k_set_sr(c, (uint16_t){sr});")
    # struct cpu has no trace bit.  m68k_get_sr shifts c->s by 13, so bit 2 of
    # c->s reproduces the 68000's T1 bit in every SR read; the game never sets
    # it, and nothing but m68k_get_sr reads c->s.
    ctx.emit(f"if ({sr} & 0x8000u) c->s = (uint8_t)(c->s | 4u);")


def _write_sr(ctx, insn, value):
    _apply_sr(ctx, materialize_expression(ctx, f"(uint16_t)({value})", hint="sr"))
    ctx.flow.after_sr_write(ctx, insn.addr + insn.length)


def _write_ccr(ctx, value):
    ccr = materialize_expression(ctx, f"(uint16_t)({value})", hint="ccr")
    ctx.emit(f"m68k_set_ccr(c, (uint16_t){ccr});")


@op("move_from_sr")
def emit_move_from_sr(ctx, insn):
    ea_write(ctx, insn.dst, 2, "m68k_get_sr(c)")


@op("move_to_ccr")
def emit_move_to_ccr(ctx, insn):
    value = materialize(ctx, insn.src, 2, hint="src")
    _write_ccr(ctx, value)


@op("move_to_sr")
def emit_move_to_sr(ctx, insn):
    value = materialize(ctx, insn.src, 2, hint="src")
    _write_sr(ctx, insn, value)


def _ccr_immediate(ctx, insn, operator):
    _write_ccr(ctx, f"m68k_get_ccr(c) {operator} 0x{insn.src.value & 0xFF:02X}u")


def _sr_immediate(ctx, insn, operator):
    _write_sr(ctx, insn, f"m68k_get_sr(c) {operator} 0x{insn.src.value & 0xFFFF:04X}u")


@op("ori_ccr")
def emit_ori_ccr(ctx, insn):
    _ccr_immediate(ctx, insn, "|")


@op("andi_ccr")
def emit_andi_ccr(ctx, insn):
    _ccr_immediate(ctx, insn, "&")


@op("eori_ccr")
def emit_eori_ccr(ctx, insn):
    _ccr_immediate(ctx, insn, "^")


@op("ori_sr")
def emit_ori_sr(ctx, insn):
    _sr_immediate(ctx, insn, "|")


@op("andi_sr")
def emit_andi_sr(ctx, insn):
    _sr_immediate(ctx, insn, "&")


@op("eori_sr")
def emit_eori_sr(ctx, insn):
    _sr_immediate(ctx, insn, "^")


@op("rte")
def emit_rte(ctx, insn):
    pc = ctx.new("pc")
    sr = ctx.new("sr")
    ctx.emit(f"uint16_t {sr} = rd16(c->a[7]);")
    ctx.emit(f"uint32_t {pc} = rd32(c->a[7] + 2u);")
    ctx.emit("c->a[7] += 6u;")
    _apply_sr(ctx, sr)
    ctx.flow.after_sr_write(ctx, pc)
    ctx.flow.ret(ctx, pc)


@op("rtr")
def emit_rtr(ctx, insn):
    pc = ctx.new("pc")
    ccr = ctx.new("ccr")
    ctx.emit(f"uint16_t {ccr} = rd16(c->a[7]);")
    ctx.emit(f"uint32_t {pc} = rd32(c->a[7] + 2u);")
    ctx.emit("c->a[7] += 6u;")
    ctx.emit(f"m68k_set_ccr(c, {ccr});")
    ctx.flow.ret(ctx, pc)


@op("trap")
def emit_trap(ctx, insn):
    ctx.flow.trap(ctx, f"trap #{insn.extra['vector']}")


@op("trapv")
def emit_trapv(ctx, insn):
    ctx.emit("if (c->v) {")
    ctx.flow.trap(ctx, "trapv")
    ctx.emit("}")


@op("chk")
def emit_chk(ctx, insn):
    bound = materialize(ctx, insn.src, 2, hint="bound")
    value = ctx.new("value")
    signed = ctx.new("checked")
    ctx.emit(f"uint32_t {value} = c->d[{insn.dst.reg}] & 0xFFFFu;")
    ctx.emit(f"int32_t {signed} = (int32_t)(int16_t){value};")
    ctx.emit(f"c->z = (uint8_t)({value} == 0u);")
    ctx.emit("c->v = 0;")
    ctx.emit("c->c = 0;")
    ctx.emit(f"if ({signed} < 0 || {signed} > (int32_t)(int16_t){bound}) {{")
    ctx.emit(f"  c->n = (uint8_t)({signed} < 0);")
    ctx.flow.trap(ctx, "chk")
    ctx.emit("}")


@op("stop")
def emit_stop(ctx, insn):
    ctx.flow.trap(ctx, "stop")


@op("reset")
def emit_reset(ctx, insn):
    ctx.flow.trap(ctx, "reset")


@op("illegal")
def emit_illegal(ctx, insn):
    ctx.flow.trap(ctx, "illegal instruction")


@op("move_usp")
def emit_move_usp(ctx, insn):
    if insn.extra.get("to_usp"):
        ctx.emit(f"c->usp = {ea_read(ctx, insn.src, 4)};")
    else:
        ea_write(ctx, insn.dst, 4, "c->usp")


_CCR_IMMEDIATES = {
    "move_to_ccr": (0x44FC, (0x0000, 0x0001, 0x0005, 0x000A, 0x0010,
                             0x0015, 0x001F, 0x0020, 0x00FF)),
    "andi_ccr": (0x023C, (0x0000, 0x0001, 0x000F, 0x0010, 0x0015,
                         0x001F, 0x00FF)),
    "ori_ccr": (0x003C, (0x0000, 0x0001, 0x000F, 0x0010, 0x0015,
                        0x001F, 0x00FF)),
    "eori_ccr": (0x0A3C, (0x0000, 0x0001, 0x000F, 0x0010, 0x0015,
                         0x001F, 0x00FF)),
}

_SR_IMMEDIATES = {
    "move_to_sr": (0x46FC, (0x0000, 0x0001, 0x001F, 0x0700, 0x2000,
                            0x2015, 0x251F, 0x2700, 0x271F, 0x8000,
                            0xA71F)),
    "andi_sr": (0x027C, (0x0000, 0x001F, 0x00FF, 0x20FF, 0x2700,
                         0xFFFF, 0x8000, 0xA71F)),
    "ori_sr": (0x007C, (0x0001, 0x001F, 0x0400, 0x0700, 0x2000,
                        0x8000, 0x8800, 0x271F)),
    "eori_sr": (0x0A7C, (0x0015, 0x00FF, 0x0700, 0x2000, 0x2015,
                         0x8000, 0xA71F)),
}


def _extra_cases():
    for table in (_CCR_IMMEDIATES, _SR_IMMEDIATES):
        for op_name, (word, immediates) in table.items():
            for immediate in immediates:
                insn = decode_encoding(word, (immediate,))
                if (
                    insn.op != op_name
                    or insn.length != 4
                    or insn.src is None
                    or insn.src.mode != "imm"
                    or insn.src.value != immediate
                ):
                    raise RuntimeError(
                        f"bad system immediate case {op_name} 0x{immediate:04X}"
                    )
                yield struct.pack(">HH", word, immediate)
