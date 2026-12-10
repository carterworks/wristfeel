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


_BIT_NUMBERS = (
    0x0000, 0x0007, 0x0008, 0x000F, 0x0010, 0x001F,
    0x0020, 0x0021, 0x00FF, 0x0108,
)

_REGISTER_MODES = (
    "dreg", "areg", "ind", "postinc", "predec", "disp", "index",
)


def _bit_mask(ctx, insn):
    bits = 0x1F if insn.size == 4 else 7
    if insn.src.mode == "imm":
        return f"0x{(1 << (insn.src.value & bits)):08X}u"
    source = materialize(ctx, insn.src, insn.size, hint="bit")
    mask = ctx.new("mask")
    ctx.emit(f"uint32_t {mask} = 1u << ({source} & 0x{bits:X}u);")
    return mask


@op("btst")
def emit_btst(ctx, insn):
    mask = _bit_mask(ctx, insn)
    value = materialize(ctx, insn.dst, insn.size, hint="src")
    ctx.emit(f"c->z = (uint8_t)(({value} & {mask}) == 0);")


def _high_bit_cycles(ctx, insn, mask):
    if insn.dst.mode != "dreg":
        return
    if insn.src.mode == "imm":
        if insn.src.value & 0x10:
            ctx.add_cycles(2)
        return
    ctx.add_cycles(f"({mask} >> 16) != 0 ? 2u : 0u")


def _modify(ctx, insn, expression):
    mask = _bit_mask(ctx, insn)
    _high_bit_cycles(ctx, insn, mask)
    addr, load = ea_read_modify(ctx, insn.dst, insn.size)
    value = materialize_expression(ctx, load, hint="src")
    ctx.emit(f"c->z = (uint8_t)(({value} & {mask}) == 0);")
    res = mask_result(ctx, expression(value, mask), insn.size)
    ea_write(ctx, insn.dst, insn.size, res, addr)


@op("bchg")
def emit_bchg(ctx, insn):
    _modify(ctx, insn, lambda value, mask: f"{value} ^ {mask}")


@op("bclr")
def emit_bclr(ctx, insn):
    _modify(ctx, insn, lambda value, mask: f"{value} & ~{mask}")


@op("bset")
def emit_bset(ctx, insn):
    _modify(ctx, insn, lambda value, mask: f"{value} | {mask}")


def _shape(insn):
    return (insn.op, insn.size, insn.src.mode, insn.dst.mode)


def _register_choice(insn):
    parts = []
    for operand in (insn.src, insn.dst):
        if operand is None:
            continue
        if operand.mode in _REGISTER_MODES:
            parts.append(operand.reg)
    return tuple(parts)


def _same_register(insn):
    src, dst = insn.src, insn.dst
    if src is None or dst is None or src.mode != dst.mode:
        return False
    if src.mode not in ("dreg", "postinc", "predec"):
        return False
    return src.reg == dst.reg


def _a7_byte(insn):
    if insn.size != 1:
        return False
    return any(
        operand is not None
        and operand.mode in ("postinc", "predec")
        and operand.reg == 7
        for operand in (insn.src, insn.dst)
    )


def _ea_extensions(mode, size):
    if mode in ("disp", "pcdisp"):
        return [(0xFFFC,), (0x0008,)]
    if mode in ("index", "pcindex"):
        return [(0x00FC,), (0x9808,)]
    if mode == "absw":
        return [(0x8000,), (0x1234,)]
    if mode == "absl":
        return [(0xFFFF, 0x8000), (0x0000, 0x1234)]
    if mode == "imm":
        if size == 4:
            return [(0x8000, 0x0000), (0x0000, 0x0001)]
        return [(0x00FF,), (0x0001,)]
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
        if FAMILY_OF.get(insn.op) != "bit":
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
        for predicate in (_same_register, _a7_byte):
            if any(predicate(insn) for _, insn in words):
                continue
            for word, insn in items:
                if word in used:
                    continue
                if predicate(insn):
                    words.append((word, insn))
                    used.add(word)
                    break

        first_word, first_insn = words[0]
        variants = _ea_extensions(first_insn.dst.mode, first_insn.size)
        if first_insn.src.mode == "imm":
            for number in _BIT_NUMBERS:
                add(first_word, (number, *variants[0]), first_insn)
            for extension in variants[1:]:
                add(first_word, (_BIT_NUMBERS[0], *extension), first_insn)
        else:
            for extension in variants:
                add(first_word, extension, first_insn)

        for word, insn in words[1:]:
            variants = _ea_extensions(insn.dst.mode, insn.size)
            if insn.src.mode == "imm":
                for extension in variants:
                    add(word, (_BIT_NUMBERS[0], *extension), insn)
                add(word, (_BIT_NUMBERS[-1], *variants[0]), insn)
            else:
                for extension in variants:
                    add(word, extension, insn)

    return encodings
