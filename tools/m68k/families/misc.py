import struct

from ..emit import (
    ea_addr,
    ea_read_modify,
    ea_write,
    materialize,
    materialize_expression,
    op,
    set_nz,
    set_vc_clear,
    write_predecrement_long,
)
from . import all_instructions, decode_encoding


_IMPLEMENTED_OPS = frozenset({
    "movem", "movep", "link", "unlk", "swap", "ext", "exg", "tas",
})

_BASE_MODES = frozenset({"ind", "postinc", "predec", "disp", "index"})

_EXG_PAIRS = frozenset({
    (0, 0), (0, 1), (1, 0), (1, 7), (7, 7),
    (7, 0), (0, 7), (3, 4), (4, 3), (2, 5),
})


def _literal(value):
    return f"0x{value & 0xFFFFFFFF:08X}u"


def _combined_register(index):
    if index < 8:
        return f"c->d[{index}]"
    return f"c->a[{index - 8}]"


def _operand_register(ea):
    return f"c->{'a' if ea.mode == 'areg' else 'd'}[{ea.reg}]"


def _store_register(ctx, size, address, register):
    value = _combined_register(register)
    if size == 2:
        ctx.emit(f"wr16({address}, (uint16_t)({value}));")
    else:
        ctx.emit(f"wr32({address}, {value});")


def _load_register(ctx, size, address, register):
    target = _combined_register(register)
    if size == 2:
        ctx.emit(f"{target} = (uint32_t)(int32_t)(int16_t)rd16({address});")
    else:
        ctx.emit(f"{target} = rd32({address});")


def _movem_store(ctx, ea, size, registers):
    if ea.mode == "predec":
        base = materialize_expression(ctx, f"c->a[{ea.reg}]", hint="base")
        for index, register in enumerate(registers):
            address = f"({base} - {(index + 1) * size}u)"
            if size == 2:
                _store_register(ctx, size, address, register)
            else:
                write_predecrement_long(ctx, address, _combined_register(register))
        if registers:
            ctx.emit(f"c->a[{ea.reg}] = {base} - {len(registers) * size}u;")
        return
    base = materialize_expression(ctx, ea_addr(ctx, ea, size), hint="base")
    for index, register in enumerate(registers):
        address = base if index == 0 else f"({base} + {index * size}u)"
        _store_register(ctx, size, address, register)


def _movem_load(ctx, ea, size, registers):
    if ea.mode == "postinc":
        base = materialize_expression(ctx, f"c->a[{ea.reg}]", hint="base")
        for index, register in enumerate(registers):
            address = base if index == 0 else f"({base} + {index * size}u)"
            _load_register(ctx, size, address, register)
        if registers:
            ctx.emit(f"c->a[{ea.reg}] = {base} + {len(registers) * size}u;")
        return
    base = materialize_expression(ctx, ea_addr(ctx, ea, size), hint="base")
    for index, register in enumerate(registers):
        address = base if index == 0 else f"({base} + {index * size}u)"
        _load_register(ctx, size, address, register)


@op("movem")
def emit_movem(ctx, insn):
    size = insn.size
    registers = insn.extra["regs"]
    extra = len(registers) * (8 if size == 4 else 4)
    if extra:
        ctx.add_cycles(extra)
    if insn.extra["to_mem"]:
        _movem_store(ctx, insn.dst, size, registers)
    else:
        _movem_load(ctx, insn.src, size, registers)
    if size == 4:
        ctx.flow.refresh_skip(ctx, 7 * extra)


@op("movep")
def emit_movep(ctx, insn):
    size = insn.size
    to_memory = insn.extra["to_mem"]
    operand = insn.dst if to_memory else insn.src
    address = materialize_expression(ctx, ea_addr(ctx, operand, size), hint="addr")
    if to_memory:
        source = materialize(ctx, insn.src, 4, hint="src")
        count = 2 if size == 2 else 4
        for index in range(count):
            shift = 8 * (count - 1 - index)
            location = address if index == 0 else f"({address} + {index * 2}u)"
            ctx.emit(f"wr8({location}, (uint8_t)({source} >> {shift}));")
        return
    count = 2 if size == 2 else 4
    terms = []
    for index in range(count):
        shift = 8 * (count - 1 - index)
        location = address if index == 0 else f"({address} + {index * 2}u)"
        term = f"(uint32_t)rd8({location})"
        if shift:
            term = f"({term} << {shift})"
        terms.append(term)
    value = materialize_expression(ctx, " | ".join(terms), hint="value")
    target = _operand_register(insn.dst)
    if size == 2:
        ctx.emit(f"{target} = ({target} & 0xFFFF0000u) | {value};")
    else:
        ctx.emit(f"{target} = {value};")


@op("link")
def emit_link(ctx, insn):
    register = insn.src.reg
    displacement = _literal(insn.extra["disp"])
    if register == 7:
        ctx.emit("c->a[7] -= 4;")
        ctx.emit("wr32(c->a[7], c->a[7]);")
        ctx.emit(f"c->a[7] = c->a[7] + {displacement};")
        return
    frame = materialize_expression(ctx, f"c->a[{register}]", hint="frame")
    ctx.emit("c->a[7] -= 4;")
    ctx.emit(f"wr32(c->a[7], {frame});")
    ctx.emit(f"c->a[{register}] = c->a[7];")
    ctx.emit(f"c->a[7] = c->a[7] + {displacement};")


@op("unlk")
def emit_unlk(ctx, insn):
    register = insn.src.reg
    if register == 7:
        ctx.emit("c->a[7] = rd32(c->a[7]);")
        return
    frame = materialize_expression(ctx, f"c->a[{register}]", hint="frame")
    ctx.emit(f"c->a[7] = {frame};")
    ctx.emit(f"c->a[{register}] = rd32({frame});")
    ctx.emit(f"c->a[7] = {frame} + 4u;")


@op("swap")
def emit_swap(ctx, insn):
    target = _operand_register(insn.dst)
    value = materialize_expression(ctx, target, hint="value")
    result = materialize_expression(
        ctx, f"({value} << 16) | ({value} >> 16)", hint="res"
    )
    ctx.emit(f"{target} = {result};")
    set_nz(ctx, result, 4)
    set_vc_clear(ctx)


@op("ext")
def emit_ext(ctx, insn):
    target = _operand_register(insn.dst)
    value = materialize_expression(ctx, target, hint="value")
    if insn.size == 2:
        result = materialize_expression(
            ctx,
            f"({value} & 0xFFFF0000u) | "
            f"((uint32_t)(int32_t)(int8_t)({value}) & 0x0000FFFFu)",
            hint="res",
        )
        ctx.emit(f"{target} = {result};")
        set_nz(ctx, result, 2)
    else:
        result = materialize_expression(
            ctx, f"(uint32_t)(int32_t)(int16_t)({value})", hint="res"
        )
        ctx.emit(f"{target} = {result};")
        set_nz(ctx, result, 4)
    set_vc_clear(ctx)


@op("exg")
def emit_exg(ctx, insn):
    source = _operand_register(insn.src)
    destination = _operand_register(insn.dst)
    temporary = materialize_expression(ctx, source, hint="tmp")
    ctx.emit(f"{source} = {destination};")
    ctx.emit(f"{destination} = {temporary};")


@op("tas")
def emit_tas(ctx, insn):
    address, load = ea_read_modify(ctx, insn.dst, 1)
    value = materialize_expression(ctx, load, hint="value")
    ctx.emit(f"c->n = (uint8_t)(({value} >> 7) & 1);")
    ctx.emit(f"c->z = (uint8_t)(({value} & 0xFFu) == 0);")
    set_vc_clear(ctx)
    ea_write(ctx, insn.dst, 1, f"({value} | 0x80u)", address)


def _ea_extensions(mode):
    if mode in ("disp", "pcdisp"):
        return [(0xFFFC,), (0x0008,)]
    if mode in ("index", "pcindex"):
        return [(0x00FC,), (0x9808,)]
    if mode == "absw":
        return [(0x8000,), (0x1234,)]
    if mode == "absl":
        return [(0xFFFF, 0x8000), (0x0000, 0x1234)]
    return [()]


def _encoding(word, extensions):
    return b"".join(struct.pack(">H", value) for value in (word, *extensions))


def _add(encodings, seen, word, extensions):
    data = _encoding(word, extensions)
    if len(data) > 10 or data in seen:
        return
    if decode_encoding(word, extensions).length != len(data):
        return
    seen.add(data)
    encodings.append(data)


def _memory_operand(insn):
    return insn.dst if insn.dst is not None else insn.src


def _choose(items):
    chosen = []
    choices = set()
    for item in items:
        register = _memory_operand(item[1]).reg
        if register in choices:
            continue
        chosen.append(item)
        choices.add(register)
        if len(chosen) == 2:
            break
    if not any(_memory_operand(insn).reg == 7 for _, insn in chosen):
        for item in items:
            if _memory_operand(item[1]).reg == 7:
                chosen.append(item)
                break
    return chosen


def _movem_masks(mode, register):
    masks = [0xFFFF, 0x0000, 0x0001, 0x8000, 0x00FF, 0xFF00]
    if mode in _BASE_MODES:
        # For -(An) the mask runs from A7 at bit 0 down to D0 at bit 15.
        bit = 15 - register if mode == "predec" else register
        masks.append(1 << bit)
        masks.append((1 << bit) | 0x0001)
    return masks


def cases(rng):
    instructions = [
        (word, insn)
        for word, insn in all_instructions()
        if insn.op in _IMPLEMENTED_OPS
    ]
    encodings = []
    seen = set()

    movem_groups = {}
    for word, insn in instructions:
        if insn.op != "movem":
            continue
        memory = _memory_operand(insn)
        key = (insn.size, insn.extra["to_mem"], memory.mode)
        movem_groups.setdefault(key, []).append((word, insn))
    for key, items in movem_groups.items():
        mode = key[2]
        for index, (word, insn) in enumerate(_choose(items)):
            register = 8 + _memory_operand(insn).reg
            masks = _movem_masks(mode, register)
            if index:
                masks = [0xFFFF, 0x8000, 0x0001]
            for mask in masks:
                for variant, extension in enumerate(_ea_extensions(mode)):
                    if variant and mask not in (0xFFFF, 0x8000):
                        continue
                    _add(encodings, seen, word, (mask, *extension))

    movep_groups = {}
    for word, insn in instructions:
        if insn.op != "movep":
            continue
        movep_groups.setdefault(
            (insn.size, insn.extra["to_mem"]), []
        ).append((word, insn))
    for items in movep_groups.values():
        for word, insn in _choose(items):
            for displacement in (0x0004, 0xFFFC, 0x0000, 0x7FFF, 0x8000):
                _add(encodings, seen, word, (displacement,))

    for word, insn in instructions:
        if insn.op == "link":
            for displacement in (0x0008, 0xFFF8, 0x0000, 0x7FFF, 0x8000, 0x0001):
                _add(encodings, seen, word, (displacement,))
        elif insn.op in ("unlk", "swap", "ext"):
            _add(encodings, seen, word, ())
        elif insn.op == "exg":
            if (insn.src.reg, insn.dst.reg) in _EXG_PAIRS:
                _add(encodings, seen, word, ())

    tas_groups = {}
    for word, insn in instructions:
        if insn.op == "tas":
            tas_groups.setdefault(insn.dst.mode, []).append((word, insn))
    for mode, items in tas_groups.items():
        chosen = items if mode == "dreg" else _choose(items)
        for word, insn in chosen:
            for extension in _ea_extensions(mode):
                _add(encodings, seen, word, extension)

    return encodings
