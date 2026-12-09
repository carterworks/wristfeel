from ..emit import (
    ea_preload_addr,
    ea_read_modify,
    ea_write,
    flag_add,
    flag_cmp,
    flag_sub,
    mask_result,
    materialize,
    materialize_expression,
    op,
    sign_extend_word,
)
from . import coverage_cases


def cases(rng):
    yield from coverage_cases("arith", rng)


def _binary(ctx, insn, adding):
    size = insn.size
    src = materialize(ctx, insn.src, size, hint="src")
    addr = ea_preload_addr(ctx, insn.dst, size)
    dst = materialize(ctx, insn.dst, size, addr, hint="dst")
    if adding:
        res = mask_result(ctx, f"{src} + {dst}", size)
        flag_add(ctx, src, dst, res, size)
    else:
        res = mask_result(ctx, f"{dst} - {src}", size)
        flag_sub(ctx, src, dst, res, size)
    ea_write(ctx, insn.dst, size, res, addr)


def _address_binary(ctx, insn, adding):
    src = materialize(ctx, insn.src, insn.size, hint="src")
    if insn.size == 2:
        src = sign_extend_word(ctx, src, hint="src")
    operator = "+" if adding else "-"
    ctx.emit(
        f"c->a[{insn.dst.reg}] = c->a[{insn.dst.reg}] {operator} {src};"
    )


def _quick(ctx, insn, adding):
    count = insn.src.value
    if insn.dst.mode == "areg":
        operator = "+" if adding else "-"
        ctx.emit(f"c->a[{insn.dst.reg}] {operator}= {count}u;")
    else:
        size = insn.size
        addr = ea_preload_addr(ctx, insn.dst, size)
        dst = materialize(ctx, insn.dst, size, addr, hint="dst")
        if adding:
            res = mask_result(ctx, f"{dst} + {count}u", size)
            flag_add(ctx, f"{count}u", dst, res, size)
        else:
            res = mask_result(ctx, f"{dst} - {count}u", size)
            flag_sub(ctx, f"{count}u", dst, res, size)
        ea_write(ctx, insn.dst, size, res, addr)


def _extended(ctx, insn, adding):
    size = insn.size
    extend = materialize_expression(ctx, "c->x", hint="x")
    src = materialize(ctx, insn.src, size, hint="src")
    addr = ea_preload_addr(ctx, insn.dst, size)
    dst = materialize(ctx, insn.dst, size, addr, hint="dst")
    if adding:
        res = mask_result(ctx, f"{src} + {dst} + {extend}", size)
        flag_add(ctx, src, dst, res, size, extend=extend, accumulate=True)
    else:
        res = mask_result(ctx, f"{dst} - {src} - {extend}", size)
        flag_sub(ctx, src, dst, res, size, extend=extend, accumulate=True)
    ea_write(ctx, insn.dst, size, res, addr)


@op("add")
def emit_add(ctx, insn):
    _binary(ctx, insn, True)


@op("sub")
def emit_sub(ctx, insn):
    _binary(ctx, insn, False)


@op("adda")
def emit_adda(ctx, insn):
    _address_binary(ctx, insn, True)


@op("suba")
def emit_suba(ctx, insn):
    _address_binary(ctx, insn, False)


@op("addi")
def emit_addi(ctx, insn):
    _binary(ctx, insn, True)


@op("subi")
def emit_subi(ctx, insn):
    _binary(ctx, insn, False)


@op("addq")
def emit_addq(ctx, insn):
    _quick(ctx, insn, True)


@op("subq")
def emit_subq(ctx, insn):
    _quick(ctx, insn, False)


@op("addx")
def emit_addx(ctx, insn):
    _extended(ctx, insn, True)


@op("subx")
def emit_subx(ctx, insn):
    _extended(ctx, insn, False)


@op("cmp")
def emit_cmp(ctx, insn):
    size = insn.size
    src = materialize(ctx, insn.src, size, hint="src")
    dst = materialize(ctx, insn.dst, size, hint="dst")
    res = mask_result(ctx, f"{dst} - {src}", size)
    flag_cmp(ctx, src, dst, res, size)


@op("cmpa")
def emit_cmpa(ctx, insn):
    src = materialize(ctx, insn.src, insn.size, hint="src")
    if insn.size == 2:
        src = sign_extend_word(ctx, src, hint="src")
    dst = materialize_expression(ctx, f"c->a[{insn.dst.reg}]", hint="dst")
    res = mask_result(ctx, f"{dst} - {src}", 4)
    flag_cmp(ctx, src, dst, res, 4)


@op("cmpi")
def emit_cmpi(ctx, insn):
    size = insn.size
    src = materialize(ctx, insn.src, size, hint="src")
    addr = ea_preload_addr(ctx, insn.dst, size)
    dst = materialize(ctx, insn.dst, size, addr, hint="dst")
    res = mask_result(ctx, f"{dst} - {src}", size)
    flag_cmp(ctx, src, dst, res, size)


@op("cmpm")
def emit_cmpm(ctx, insn):
    size = insn.size
    src = materialize(ctx, insn.src, size, hint="src")
    dst = materialize(ctx, insn.dst, size, hint="dst")
    res = mask_result(ctx, f"{dst} - {src}", size)
    flag_cmp(ctx, src, dst, res, size)


@op("neg")
def emit_neg(ctx, insn):
    size = insn.size
    addr, load = ea_read_modify(ctx, insn.dst, size)
    value = materialize_expression(ctx, load, hint="src")
    res = mask_result(ctx, f"0u - {value}", size)
    flag_sub(ctx, value, "0u", res, size)
    ea_write(ctx, insn.dst, size, res, addr)


@op("negx")
def emit_negx(ctx, insn):
    size = insn.size
    extend = materialize_expression(ctx, "c->x", hint="x")
    addr, load = ea_read_modify(ctx, insn.dst, size)
    value = materialize_expression(ctx, load, hint="src")
    res = mask_result(ctx, f"0u - {value} - {extend}", size)
    flag_sub(ctx, value, "0u", res, size, extend=extend, accumulate=True)
    ea_write(ctx, insn.dst, size, res, addr)
