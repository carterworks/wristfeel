from ..emit import (
    ea_preload_addr,
    ea_read_modify,
    ea_write,
    mask_result,
    materialize,
    materialize_expression,
    op,
    set_logic_flags,
)
from . import coverage_cases


def cases(rng):
    yield from coverage_cases("logic", rng)


def _binary(ctx, insn, operator):
    size = insn.size
    src = materialize(ctx, insn.src, size, hint="src")
    addr = ea_preload_addr(ctx, insn.dst, size)
    dst = materialize(ctx, insn.dst, size, addr, hint="dst")
    res = mask_result(ctx, f"{src} {operator} {dst}", size)
    set_logic_flags(ctx, res, size)
    ea_write(ctx, insn.dst, size, res, addr)


@op("and")
def emit_and(ctx, insn):
    _binary(ctx, insn, "&")


@op("andi")
def emit_andi(ctx, insn):
    _binary(ctx, insn, "&")


@op("or")
def emit_or(ctx, insn):
    _binary(ctx, insn, "|")


@op("ori")
def emit_ori(ctx, insn):
    _binary(ctx, insn, "|")


@op("eor")
def emit_eor(ctx, insn):
    _binary(ctx, insn, "^")


@op("eori")
def emit_eori(ctx, insn):
    _binary(ctx, insn, "^")


@op("not")
def emit_not(ctx, insn):
    size = insn.size
    addr, load = ea_read_modify(ctx, insn.dst, size)
    value = materialize_expression(ctx, load, hint="src")
    res = mask_result(ctx, f"~{value}", size)
    set_logic_flags(ctx, res, size)
    ea_write(ctx, insn.dst, size, res, addr)
