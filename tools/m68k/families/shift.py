import struct

from ..emit import (
    ea_read_modify,
    ea_write,
    mask_literal,
    mask_result,
    materialize,
    materialize_expression,
    op,
    set_nz,
)
from . import FAMILY_OF, all_instructions, coverage_cases


def cases(rng):
    yield from coverage_cases("shift", rng)
    yield from _immediate_count_cases()
    yield from _register_count_cases()


def _shift_words():
    for word, insn in all_instructions():
        if FAMILY_OF.get(insn.op) == "shift":
            yield word, insn


def _immediate_count_cases():
    chosen = {}
    for word, insn in _shift_words():
        if insn.src is None or insn.src.mode != "imm":
            continue
        if insn.dst.reg != insn.src.value % 8:
            continue
        chosen.setdefault((insn.op, insn.size, insn.src.value), word)
    return [struct.pack(">H", word) for word in chosen.values()]


def _register_count_cases():
    chosen = {}
    for word, insn in _shift_words():
        if insn.src is None or insn.src.mode != "dreg":
            continue
        if insn.dst.reg != (insn.src.reg + 1) % 8:
            continue
        chosen.setdefault((insn.op, insn.size, insn.src.reg), word)
    return [struct.pack(">H", word) for word in chosen.values()]


def _bits(size):
    return size * 8


def _u32(value):
    return f"0x{value & 0xFFFFFFFF:08X}u"


def _top_bits(size, count):
    bits = _bits(size)
    if count >= bits:
        return (1 << bits) - 1
    return ((1 << bits) - 1) ^ ((1 << (bits - count)) - 1)


def _top_bits_expression(size, count):
    bits = _bits(size)
    return f"({mask_literal(size)} ^ ((1u << ({bits} - {count})) - 1u))"


def _nested(ctx, body):
    start = len(ctx.lines)
    body()
    for index in range(start, len(ctx.lines)):
        ctx.lines[index] = "  " + ctx.lines[index]


def _set_cx(ctx, expression):
    ctx.emit(f"c->x = c->c = (uint8_t)({expression});")


def _set_c(ctx, expression):
    ctx.emit(f"c->c = (uint8_t)({expression});")


def _clear_v(ctx):
    ctx.emit("c->v = 0;")


def _zero_count(ctx, kind, size, src):
    if kind in ("roxl", "roxr"):
        ctx.emit("c->c = c->x;")
    else:
        ctx.emit("c->c = 0;")
    _clear_v(ctx)
    set_nz(ctx, src, size)


def _wide_rotate(ctx, left, size, count, src):
    bits = _bits(size)
    wide_mask = (1 << (bits + 1)) - 1
    x = materialize_expression(ctx, "c->x", hint="x")
    wide = ctx.new("wide")
    ctx.emit(f"uint64_t {wide} = (uint64_t){src} | ((uint64_t){x} << {bits});")
    result = ctx.new("wide_res")
    if left:
        rotated = f"({wide} << {count}) | ({wide} >> ({bits} + 1 - ({count})))"
    else:
        rotated = f"({wide} >> {count}) | ({wide} << ({bits} + 1 - ({count})))"
    ctx.emit(f"uint64_t {result} = ({rotated}) & 0x{wide_mask:X}ull;")
    ctx.emit(f"c->x = c->c = (uint8_t)(({result} >> {bits}) & 1u);")
    _clear_v(ctx)
    res = mask_result(ctx, f"(uint32_t){result}", size)
    set_nz(ctx, res, size)
    return res


def _operation(ctx, kind, size, count, src):
    bits = _bits(size)
    mask = mask_literal(size)
    sign = _u32(1 << (bits - 1))
    if kind == "asl":
        res = mask_result(ctx, f"{src} << {count}", size)
        _set_cx(ctx, f"({src} >> {bits - count}) & 1u")
        top = _top_bits(size, count + 1)
        if count >= bits:
            ctx.emit(f"c->v = (uint8_t)(({src} & {_u32(top)}) != 0);")
        else:
            ctx.emit(
                f"c->v = (uint8_t)(({src} & {_u32(top)}) != 0 && "
                f"({src} & {_u32(top)}) != {_u32(top)});"
            )
        set_nz(ctx, res, size)
        return res
    if kind == "asr":
        fill = _top_bits(size, count)
        res = mask_result(
            ctx,
            f"({src} >> {count}) | (({src} & {sign}) ? {_u32(fill)} : 0u)",
            size,
        )
        _set_cx(ctx, f"({src} >> {count - 1}) & 1u")
        _clear_v(ctx)
        set_nz(ctx, res, size)
        return res
    if kind == "lsr":
        res = mask_result(ctx, f"{src} >> {count}", size)
        _set_cx(ctx, f"({src} >> {count - 1}) & 1u")
        _clear_v(ctx)
        set_nz(ctx, res, size)
        return res
    if kind == "lsl":
        res = mask_result(ctx, f"{src} << {count}", size)
        _set_cx(ctx, f"({src} >> {bits - count}) & 1u")
        _clear_v(ctx)
        set_nz(ctx, res, size)
        return res
    if kind == "rol":
        shift = count % bits
        if shift == 0:
            res = src
        else:
            res = mask_result(
                ctx,
                f"({src} << {shift}) | ({src} >> {bits - shift})",
                size,
            )
        _set_c(ctx, f"({src} >> {bits - count}) & 1u")
        _clear_v(ctx)
        set_nz(ctx, res, size)
        return res
    if kind == "ror":
        shift = count % bits
        if shift == 0:
            res = src
        else:
            res = mask_result(
                ctx,
                f"({src} >> {shift}) | ({src} << {bits - shift})",
                size,
            )
        _set_c(ctx, f"({src} >> {count - 1}) & 1u")
        _clear_v(ctx)
        set_nz(ctx, res, size)
        return res
    if kind == "roxl":
        return _wide_rotate(ctx, True, size, count, src)
    if kind == "roxr":
        return _wide_rotate(ctx, False, size, count, src)
    raise AssertionError(kind)


def _immediate(ctx, insn, kind):
    size = insn.size
    count = insn.src.value
    ctx.add_cycles(2 * count)
    src = materialize(ctx, insn.dst, size, hint="src")
    res = _operation(ctx, kind, size, count, src)
    ea_write(ctx, insn.dst, size, res)


def _memory(ctx, insn, kind):
    addr, load = ea_read_modify(ctx, insn.dst, 2)
    src = materialize_expression(ctx, load, hint="src")
    res = _operation(ctx, kind, 2, 1, src)
    ea_write(ctx, insn.dst, 2, res, addr)


def _register(ctx, insn, kind):
    size = insn.size
    bits = _bits(size)
    count = materialize(ctx, insn.src, 4, hint="count")
    ctx.emit(f"{count} &= 0x3Fu;")
    ctx.add_cycles(f"2 * {count}")
    ctx.flow.refresh_skip(ctx, f"14 * {count}", condition=f"{count} != 0")
    src = materialize(ctx, insn.dst, size, hint="src")

    ctx.emit(f"if ({count} == 0) {{")
    _nested(ctx, lambda: _zero_count(ctx, kind, size, src))

    if kind in ("asl", "asr"):
        ctx.emit(f"}} else if ({count} < {bits}) {{")
        _nested(ctx, lambda: _register_small(ctx, kind, size, count, src))
        ctx.emit("} else {")
        _nested(ctx, lambda: _register_large(ctx, kind, size, count, src))
    elif kind in ("lsr", "lsl"):
        ctx.emit(f"}} else if ({count} <= {bits}) {{")
        _nested(ctx, lambda: _register_small(ctx, kind, size, count, src))
        ctx.emit("} else {")
        _nested(ctx, lambda: _register_large(ctx, kind, size, count, src))
    else:
        ctx.emit("} else {")
        _nested(ctx, lambda: _register_rotate(ctx, kind, size, count, src))
    ctx.emit("}")


def _register_small(ctx, kind, size, count, src):
    bits = _bits(size)
    mask = mask_literal(size)
    sign = _u32(1 << (bits - 1))
    if kind == "asl":
        res = mask_result(ctx, f"{src} << {count}", size)
        _set_cx(ctx, f"({src} >> ({bits} - {count})) & 1u")
        top = _top_bits_expression(size, f"({count} + 1)")
        ctx.emit(
            f"c->v = (uint8_t)(({src} & {top}) != 0 && "
            f"({src} & {top}) != {top});"
        )
    elif kind == "asr":
        fill = _top_bits_expression(size, count)
        res = mask_result(
            ctx,
            f"({src} >> {count}) | (({src} & {sign}) ? {fill} : 0u)",
            size,
        )
        _set_cx(ctx, f"({src} >> ({count} - 1)) & 1u")
        _clear_v(ctx)
    elif kind == "lsr":
        res = mask_result(ctx, f"(uint32_t)((uint64_t){src} >> {count})", size)
        _set_cx(ctx, f"({src} >> ({count} - 1)) & 1u")
        _clear_v(ctx)
    elif kind == "lsl":
        res = mask_result(
            ctx,
            f"(uint32_t)(((uint64_t){src} << {count}) & {mask})",
            size,
        )
        _set_cx(ctx, f"({src} >> ({bits} - {count})) & 1u")
        _clear_v(ctx)
    else:
        raise AssertionError(kind)
    set_nz(ctx, res, size)
    ea_write(ctx, ctx.insn.dst, size, res)


def _register_large(ctx, kind, size, count, src):
    mask = mask_literal(size)
    sign = _u32(1 << (_bits(size) - 1))
    if kind == "asl":
        res = mask_result(ctx, "0u", size)
        _set_cx(
            ctx,
            f"(({count} == {_bits(size)}) ? ({src} & 1u) : 0u)",
        )
        ctx.emit(f"c->v = (uint8_t)(({src} != 0));")
    elif kind == "asr":
        res = mask_result(ctx, f"({src} & {sign}) ? {mask} : 0u", size)
        _set_cx(ctx, f"({src} >> {_bits(size) - 1}) & 1u")
        _clear_v(ctx)
    else:
        res = mask_result(ctx, "0u", size)
        _set_cx(ctx, "0u")
        _clear_v(ctx)
    set_nz(ctx, res, size)
    ea_write(ctx, ctx.insn.dst, size, res)


def _register_rotate(ctx, kind, size, count, src):
    bits = _bits(size)
    mask = mask_literal(size)
    shift = ctx.new("shift")
    res = ctx.new("res")
    if kind in ("rol", "ror"):
        ctx.emit(f"uint32_t {shift} = {count} % {bits};")
        ctx.emit(f"uint32_t {res} = {src};")
        ctx.emit(f"if ({shift} != 0) {{")
        if kind == "rol":
            rotated = f"({src} << {shift}) | ({src} >> ({bits} - {shift}))"
        else:
            rotated = f"({src} >> {shift}) | ({src} << ({bits} - {shift}))"
        ctx.emit(f"  {res} = ({rotated}) & {mask};")
        ctx.emit("}")
        if kind == "rol":
            _set_c(ctx, f"({src} >> (({bits} - {shift}) % {bits})) & 1u")
        else:
            _set_c(ctx, f"({src} >> (({count} - 1) % {bits})) & 1u")
        _clear_v(ctx)
        set_nz(ctx, res, size)
        ea_write(ctx, ctx.insn.dst, size, res)
        return

    left = kind == "roxl"
    wide_mask = (1 << (bits + 1)) - 1
    x = materialize_expression(ctx, "c->x", hint="x")
    wide = ctx.new("wide")
    ctx.emit(f"uint64_t {wide} = (uint64_t){src} | ((uint64_t){x} << {bits});")
    ctx.emit(f"uint32_t {shift} = {count} % {bits + 1};")
    ctx.emit(f"uint64_t {res} = {wide};")
    ctx.emit(f"if ({shift} != 0) {{")
    if left:
        rotated = f"({wide} << {shift}) | ({wide} >> ({bits} + 1 - {shift}))"
    else:
        rotated = f"({wide} >> {shift}) | ({wide} << ({bits} + 1 - {shift}))"
    ctx.emit(f"  {res} = ({rotated}) & 0x{wide_mask:X}ull;")
    ctx.emit("}")
    ctx.emit(f"c->x = c->c = (uint8_t)(({res} >> {bits}) & 1u);")
    _clear_v(ctx)
    value = mask_result(ctx, f"(uint32_t){res}", size)
    set_nz(ctx, value, size)
    ea_write(ctx, ctx.insn.dst, size, value)


def _dispatch(ctx, insn, kind):
    if insn.src is None:
        _memory(ctx, insn, kind)
    elif insn.src.mode == "imm":
        _immediate(ctx, insn, kind)
    else:
        _register(ctx, insn, kind)


@op("asl")
def emit_asl(ctx, insn):
    _dispatch(ctx, insn, "asl")


@op("asr")
def emit_asr(ctx, insn):
    _dispatch(ctx, insn, "asr")


@op("lsl")
def emit_lsl(ctx, insn):
    _dispatch(ctx, insn, "lsl")


@op("lsr")
def emit_lsr(ctx, insn):
    _dispatch(ctx, insn, "lsr")


@op("rol")
def emit_rol(ctx, insn):
    _dispatch(ctx, insn, "rol")


@op("ror")
def emit_ror(ctx, insn):
    _dispatch(ctx, insn, "ror")


@op("roxl")
def emit_roxl(ctx, insn):
    _dispatch(ctx, insn, "roxl")


@op("roxr")
def emit_roxr(ctx, insn):
    _dispatch(ctx, insn, "roxr")
