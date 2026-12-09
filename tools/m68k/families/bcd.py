import struct

from ..emit import (
    ea_read_modify,
    ea_write,
    mask_result,
    materialize,
    materialize_expression,
    op,
)
from . import FAMILY_OF, all_instructions, decode_encoding


_REGISTER_MODES = (
    "dreg", "areg", "ind", "postinc", "predec", "disp", "index",
)


def _operands(ctx, insn):
    src = materialize(ctx, insn.src, 1, hint="src")
    addr, load = ea_read_modify(ctx, insn.dst, 1)
    dst = materialize_expression(ctx, load, hint="dst")
    extend = materialize_expression(ctx, "c->x", hint="x")
    return src, dst, extend, addr


def _decimal_add(ctx, insn):
    src, dst, extend, addr = _operands(ctx, insn)
    low = materialize_expression(
        ctx, f"({src} & 0x0Fu) + ({dst} & 0x0Fu) + {extend}", hint="low"
    )
    inverted = materialize_expression(ctx, f"~{low}", hint="inverted")
    res = materialize_expression(ctx, low, hint="res")
    ctx.emit(f"if ({res} > 9u) {res} += 6u;")
    ctx.emit(f"{res} += ({src} & 0xF0u) + ({dst} & 0xF0u);")
    carry = materialize_expression(ctx, f"({res} > 0x99u)", hint="carry")
    ctx.emit(f"if ({carry}) {res} -= 0xA0u;")
    out = mask_result(ctx, res, 1, hint="out")
    ctx.emit(f"c->v = (uint8_t)((({inverted} & {res}) >> 7) & 1u);")
    ctx.emit(f"c->n = (uint8_t)(({res} >> 7) & 1u);")
    ctx.emit(f"c->z = (uint8_t)(c->z && ({out} == 0));")
    ctx.emit(f"c->x = c->c = (uint8_t){carry};")
    ea_write(ctx, insn.dst, 1, out, addr)


def _decimal_subtract(ctx, insn):
    src, dst, extend, addr = _operands(ctx, insn)
    low = materialize_expression(
        ctx, f"({dst} & 0x0Fu) - ({src} & 0x0Fu) - {extend}", hint="low"
    )
    inverted = materialize_expression(ctx, f"~{low}", hint="inverted")
    res = materialize_expression(ctx, low, hint="res")
    ctx.emit(f"if ({res} > 9u) {res} -= 6u;")
    ctx.emit(f"{res} += ({dst} & 0xF0u) - ({src} & 0xF0u);")
    carry = materialize_expression(ctx, f"({res} > 0x99u)", hint="carry")
    ctx.emit(f"if ({carry}) {res} += 0xA0u;")
    out = mask_result(ctx, res, 1, hint="out")
    ctx.emit(f"c->v = (uint8_t)((({inverted} & {out}) >> 7) & 1u);")
    ctx.emit(f"c->n = (uint8_t)(({out} >> 7) & 1u);")
    ctx.emit(f"c->z = (uint8_t)(c->z && ({out} == 0));")
    ctx.emit(f"c->x = c->c = (uint8_t){carry};")
    ea_write(ctx, insn.dst, 1, out, addr)


@op("abcd")
def emit_abcd(ctx, insn):
    _decimal_add(ctx, insn)


@op("sbcd")
def emit_sbcd(ctx, insn):
    _decimal_subtract(ctx, insn)


@op("nbcd")
def emit_nbcd(ctx, insn):
    addr, load = ea_read_modify(ctx, insn.dst, 1)
    dst = materialize_expression(ctx, load, hint="dst")
    extend = materialize_expression(ctx, "c->x", hint="x")
    raw = mask_result(ctx, f"0x9Au - {dst} - {extend}", 1, hint="raw")
    changed = ctx.new("changed")
    ctx.emit(f"uint32_t {changed} = ({raw} != 0x9Au);")
    res = materialize_expression(ctx, raw, hint="res")
    ctx.emit(f"if (({res} & 0x0Fu) == 0x0Au) {res} = ({res} & 0xF0u) + 0x10u;")
    out = mask_result(ctx, res, 1, hint="out")
    inverted = materialize_expression(ctx, f"~{raw}", hint="inverted")
    ctx.emit(
        f"c->v = (uint8_t)({changed} ? ((({inverted} & {out}) >> 7) & 1u) : 0u);"
    )
    ctx.emit(f"c->n = (uint8_t)({changed} ? (({out} >> 7) & 1u) : 1u);")
    ctx.emit(f"c->z = (uint8_t)({changed} ? (c->z && ({out} == 0)) : c->z);")
    ctx.emit(f"c->x = c->c = (uint8_t){changed};")
    if insn.dst.mode == "dreg":
        keep = 0xFFFFFFFF ^ 0xFF
        ctx.emit(
            f"if ({changed}) c->d[{insn.dst.reg}] = "
            f"(c->d[{insn.dst.reg}] & 0x{keep:08X}u) | ({out} & 0xFFu);"
        )
    else:
        ctx.emit(f"if ({changed}) wr8({addr}, {out});")


def _shape(insn):
    return (
        insn.op,
        insn.size,
        insn.src.mode if insn.src is not None else None,
        insn.dst.mode if insn.dst is not None else None,
    )


def _reg(operand):
    if operand is None or operand.mode not in _REGISTER_MODES:
        return None
    return operand.reg


def _register_choice(insn):
    parts = []
    for operand in (insn.src, insn.dst):
        if _reg(operand) is not None:
            parts.append(operand.reg)
    return tuple(parts)


def _same_register(insn):
    if insn.src is None or insn.dst is None:
        return False
    if insn.src.mode != insn.dst.mode:
        return False
    if insn.src.mode not in ("dreg", "postinc", "predec"):
        return False
    return insn.src.reg == insn.dst.reg


def _ea_extensions(mode):
    if mode == "disp":
        return [(0xFFFC,), (0x0008,)]
    if mode == "index":
        return [(0x00FC,), (0x9808,)]
    if mode == "absw":
        return [(0x8000,), (0x1234,)]
    if mode == "absl":
        return [(0xFFFF, 0x8000), (0x0000, 0x1234)]
    return [()]


def _encoding(word, extensions):
    return b"".join(struct.pack(">H", value) for value in (word, *extensions))


def _matches(word, extensions, insn):
    candidate = decode_encoding(word, extensions)
    if _shape(candidate) != _shape(insn):
        return False
    return candidate.length == 2 * (1 + len(extensions))


def cases(rng):
    groups = {}
    for word, insn in all_instructions():
        if FAMILY_OF.get(insn.op) != "bcd":
            continue
        groups.setdefault(_shape(insn), []).append((word, insn))

    encodings = []
    seen = set()

    def add(word, extensions, insn):
        if not _matches(word, extensions, insn):
            return
        data = _encoding(word, extensions)
        if data in seen:
            return
        seen.add(data)
        encodings.append(data)

    for items in groups.values():
        words = []
        choices = set()
        for word, insn in items:
            choice = _register_choice(insn)
            if choice in choices:
                continue
            words.append((word, insn))
            choices.add(choice)
            if len(words) == 2:
                break
        if not words:
            continue
        used = {word for word, _ in words}

        def take(predicate):
            for word, insn in items:
                if word in used:
                    continue
                if predicate(insn):
                    words.append((word, insn))
                    used.add(word)
                    return

        take(_same_register)
        take(lambda insn: _reg(insn.src) == 7 and _reg(insn.dst) != 7)
        take(lambda insn: _reg(insn.dst) == 7 and _reg(insn.src) != 7)
        take(lambda insn: _reg(insn.src) == 7 and _reg(insn.dst) == 7)

        for word, insn in words:
            for extension in _ea_extensions(insn.dst.mode):
                add(word, extension, insn)

    return encodings
