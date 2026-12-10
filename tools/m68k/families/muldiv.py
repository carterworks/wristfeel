from struct import pack

from ..emit import materialize, op, set_nz, set_vc_clear
from . import coverage_cases, decode_encoding


def _popcount(ctx, expression, hint="bits"):
    total = ctx.new(hint)
    ctx.emit(f"uint32_t {total} = {expression};")
    ctx.emit(f"{total} = {total} - (({total} >> 1) & 0x55555555u);")
    ctx.emit(
        f"{total} = ({total} & 0x33333333u) + "
        f"(({total} >> 2) & 0x33333333u);"
    )
    ctx.emit(f"{total} = ({total} + ({total} >> 4)) & 0x0F0F0F0Fu;")
    ctx.emit(f"{total} = ({total} * 0x01010101u) >> 24;")
    return total


def _multiply(ctx, insn, signed):
    source = materialize(ctx, insn.src, 2, hint="src")
    if signed:
        multiplier = ctx.new("multiplier")
        ctx.emit(
            f"uint32_t {multiplier} = (uint32_t)(int32_t)(int16_t){source};"
        )
        ctx.add_cycles(f"m68k_muls_extra_cycles((uint16_t){source})")
    else:
        multiplier = source
        cycles = _popcount(ctx, source, hint="cycles")
        ctx.add_cycles(f"2 * {cycles}")
    register = insn.dst.reg
    if signed:
        destination = ctx.new("dst")
        ctx.emit(
            f"uint32_t {destination} = (uint32_t)(int32_t)(int16_t)"
            f"(c->d[{register}] & 0xFFFFu);"
        )
    else:
        destination = ctx.new("dst")
        ctx.emit(f"uint32_t {destination} = c->d[{register}] & 0xFFFFu;")
    result = ctx.new("res")
    ctx.emit(f"uint32_t {result} = {multiplier} * {destination};")
    ctx.emit(f"c->d[{register}] = {result};")
    set_nz(ctx, result, 4)
    set_vc_clear(ctx)


def _indented(ctx, emit, pad):
    start = len(ctx.lines)
    emit()
    ctx.lines[start:] = [pad + line for line in ctx.lines[start:]]


def _indented_div_flags(ctx, value, pad):
    def flags():
        set_nz(ctx, value, 2)
        set_vc_clear(ctx)
    _indented(ctx, flags, pad)


def _refresh_skip(ctx, divide_cycles, pad):
    _indented(
        ctx, lambda: ctx.flow.refresh_skip(ctx, f"7 * {divide_cycles}"), pad
    )


def _divide(ctx, insn, signed):
    source = materialize(ctx, insn.src, 2, hint="src")
    register = insn.dst.reg
    quotient = ctx.new("quotient")
    remainder = ctx.new("remainder")
    ctx.emit(f"if ({source} == 0) {{")
    ctx.flow.trap(ctx, "division by zero")
    ctx.emit("} else {")
    dividend = ctx.new("dividend")
    ctx.emit(f"  uint32_t {dividend} = c->d[{register}];")
    divide_cycles = ctx.new("divide_cycles")
    helper = "m68k_divs_cycles" if signed else "m68k_divu_cycles"
    ctx.emit(
        f"  unsigned {divide_cycles} = {helper}({dividend}, (uint16_t){source});"
    )
    _indented(ctx, lambda: ctx.add_cycles(divide_cycles), "  ")
    if signed:
        special = ctx.new("special")
        ctx.emit(
            f"  uint32_t {special} = ({dividend} == 0x80000000u) && "
            f"({source} == 0xFFFFu);"
        )
        value = ctx.new("value")
        divisor = ctx.new("divisor")
        ctx.emit(f"  int32_t {value} = {special} ? 0 : (int32_t){dividend};")
        ctx.emit(
            f"  int32_t {divisor} = {special} ? 1 : (int32_t)(int16_t)"
            f"{source};"
        )
        ctx.emit(f"  int32_t {quotient} = {value} / {divisor};")
        ctx.emit(f"  int32_t {remainder} = {value} % {divisor};")
        ctx.emit(f"  if ({special}) {{")
        ctx.emit(f"    c->d[{register}] = 0;")
        ctx.emit("    c->n = 0;")
        ctx.emit("    c->z = 1;")
        ctx.emit("    c->v = 0;")
        ctx.emit("    c->c = 0;")
        ctx.emit(f"  }} else if ({quotient} < -32768 || {quotient} > 32767) {{")
        ctx.emit("    c->v = 1;")
        ctx.emit("  } else {")
        ctx.emit(
            f"    c->d[{register}] = (uint32_t)(uint16_t){quotient} | "
            f"((uint32_t){remainder} << 16);"
        )
        _indented_div_flags(ctx, quotient, "    ")
        ctx.emit("  }")
        _refresh_skip(ctx, divide_cycles, "  ")
    else:
        ctx.emit(f"  uint32_t {quotient} = {dividend} / {source};")
        ctx.emit(f"  uint32_t {remainder} = {dividend} % {source};")
        ctx.emit(f"  if ({quotient} > 0xFFFFu) {{")
        ctx.emit("    c->v = 1;")
        ctx.emit("  } else {")
        ctx.emit(
            f"    c->d[{register}] = {quotient} | ({remainder} << 16);"
        )
        _indented_div_flags(ctx, quotient, "    ")
        _refresh_skip(ctx, divide_cycles, "    ")
        ctx.emit("  }")
    ctx.emit("}")


@op("mulu")
def emit_mulu(ctx, insn):
    _multiply(ctx, insn, False)


@op("muls")
def emit_muls(ctx, insn):
    _multiply(ctx, insn, True)


@op("divu")
def emit_divu(ctx, insn):
    _divide(ctx, insn, False)


@op("divs")
def emit_divs(ctx, insn):
    _divide(ctx, insn, True)


_MULDIV_FIELD = {
    "mulu": (0xC, 3), "muls": (0xC, 7),
    "divu": (0x8, 3), "divs": (0x8, 7),
}


def _immediate_case(op_name, register, immediate):
    line, group = _MULDIV_FIELD[op_name]
    word = (line << 12) | (register << 9) | (group << 6) | (7 << 3) | 4
    insn = decode_encoding(word, (immediate,))
    if (
        insn.op != op_name
        or insn.size != 2
        or insn.length != 4
        or insn.src.mode != "imm"
        or insn.src.value != immediate
        or insn.dst.reg != register
    ):
        raise RuntimeError(f"bad extra muldiv case {op_name} {register} {immediate}")
    return pack(">HH", word, immediate)


# Random 32-bit dividends overflow a 16-bit quotient almost always, so the
# no-overflow path needs large immediate divisors. divs #$FFFF also reaches the
# 0x80000000 / -1 special case; the multiply sources pick extreme popcounts and
# bit-transition counts for the data-dependent cycle extras.
_EXTRA_CASES = (
    ("mulu", 0, 0xFFFF),
    ("mulu", 1, 0x5555),
    ("muls", 2, 0xFFFF),
    ("muls", 3, 0xAAAA),
    ("divu", 0, 0xFFFF),
    ("divu", 1, 0x4000),
    ("divs", 0, 0xFFFF),
    ("divs", 1, 0xFFFF),
    ("divs", 2, 0xFFFF),
    ("divs", 3, 0xFFFF),
    ("divs", 4, 0xFFFF),
    ("divs", 5, 0xFFFF),
    ("divs", 6, 0xFFFF),
    ("divs", 7, 0xFFFF),
    ("divs", 0, 0x7FFF),
    ("divs", 1, 0x4000),
    ("divs", 2, 0xC000),
)


def cases(rng):
    yield from coverage_cases("muldiv", rng)
    for op_name, register, immediate in _EXTRA_CASES:
        yield _immediate_case(op_name, register, immediate)
