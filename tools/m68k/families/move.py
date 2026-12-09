from ..emit import (
    ea_addr,
    ea_preload_addr,
    ea_write,
    materialize,
    materialize_expression,
    op,
    set_logic_flags,
    set_nz,
    set_vc_clear,
    write_predecrement_long,
)
from . import coverage_cases


def cases(rng):
    yield from coverage_cases("move", rng)


@op("move")
def emit_move(ctx, insn):
    size = insn.size
    src = materialize(ctx, insn.src, size, hint="src")
    addr = ea_preload_addr(ctx, insn.dst, size)
    if size == 4 and insn.dst.mode == "predec":
        write_predecrement_long(ctx, addr, src)
    else:
        ea_write(ctx, insn.dst, size, src, addr)
    set_logic_flags(ctx, src, size)


@op("movea")
def emit_movea(ctx, insn):
    size = insn.size
    src = materialize(ctx, insn.src, size, hint="src")
    if size == 2:
        ctx.emit(f"c->a[{insn.dst.reg}] = (uint32_t)(int32_t)(int16_t)({src});")
    else:
        ctx.emit(f"c->a[{insn.dst.reg}] = {src};")


@op("moveq")
def emit_moveq(ctx, insn):
    dst = insn.dst.reg
    value = materialize_expression(ctx, f"0x{insn.src.value & 0xFFFFFFFF:08X}u", hint="src")
    ctx.emit(f"c->d[{dst}] = {value};")
    set_logic_flags(ctx, value, 4)


@op("lea")
def emit_lea(ctx, insn):
    address = ea_addr(ctx, insn.src, 4)
    ctx.emit(f"c->a[{insn.dst.reg}] = {address};")


@op("pea")
def emit_pea(ctx, insn):
    address = materialize_expression(ctx, ea_addr(ctx, insn.src, 4), hint="addr")
    ctx.emit("c->a[7] -= 4;")
    ctx.emit(f"wr32(c->a[7], {address});")


@op("clr")
def emit_clr(ctx, insn):
    ea_write(ctx, insn.dst, insn.size, "0u")
    ctx.emit("c->n = 0;")
    ctx.emit("c->z = 1;")
    set_vc_clear(ctx)


@op("tst")
def emit_tst(ctx, insn):
    value = materialize(ctx, insn.dst, insn.size, hint="value")
    set_nz(ctx, value, insn.size)
    set_vc_clear(ctx)
