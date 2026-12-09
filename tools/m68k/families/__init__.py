import importlib
import struct
from itertools import product

from ..decode import decode


FAMILY_NAMES = (
    "move", "arith", "flow", "logic", "shift", "bit", "muldiv", "bcd",
    "system", "misc",
)

FAMILY_OF = {
    "move": "move", "movea": "move", "moveq": "move", "lea": "move",
    "pea": "move", "clr": "move", "tst": "move",
    "add": "arith", "adda": "arith", "addi": "arith", "addq": "arith",
    "addx": "arith", "sub": "arith", "suba": "arith", "subi": "arith",
    "subq": "arith", "subx": "arith", "cmp": "arith", "cmpa": "arith",
    "cmpi": "arith", "cmpm": "arith", "neg": "arith", "negx": "arith",
    "bra": "flow", "bcc": "flow", "bsr": "flow", "dbcc": "flow",
    "scc": "flow", "jmp": "flow", "jsr": "flow", "rts": "flow",
    "nop": "flow",
    "and": "logic", "andi": "logic", "or": "logic", "ori": "logic",
    "eor": "logic", "eori": "logic", "not": "logic",
    "asl": "shift", "asr": "shift", "lsl": "shift", "lsr": "shift",
    "rol": "shift", "ror": "shift", "roxl": "shift", "roxr": "shift",
    "btst": "bit", "bchg": "bit", "bclr": "bit", "bset": "bit",
    "mulu": "muldiv", "muls": "muldiv", "divu": "muldiv", "divs": "muldiv",
    "abcd": "bcd", "sbcd": "bcd", "nbcd": "bcd",
    "movem": "misc", "movep": "misc", "link": "misc", "unlk": "misc",
    "swap": "misc", "ext": "misc", "exg": "misc", "tas": "misc",
    "move_from_sr": "system", "move_to_sr": "system",
    "move_to_ccr": "system", "move_usp": "system",
    "ori_ccr": "system", "ori_sr": "system",
    "andi_ccr": "system", "andi_sr": "system",
    "eori_ccr": "system", "eori_sr": "system",
    "rte": "system", "rtr": "system", "trap": "system",
    "trapv": "system", "chk": "system", "stop": "system", "reset": "system",
    "illegal": "system",
}

_SCRATCH = bytearray(0x1000 + 2 + 8)
_INSTRUCTIONS = None


def decode_encoding(word, extensions=()):
    _SCRATCH[0x1000] = (word >> 8) & 0xFF
    _SCRATCH[0x1001] = word & 0xFF
    for index in range(4):
        value = extensions[index] if index < len(extensions) else 0
        _SCRATCH[0x1002 + 2 * index] = (value >> 8) & 0xFF
        _SCRATCH[0x1003 + 2 * index] = value & 0xFF
    return decode(_SCRATCH, 0x1000)


def all_instructions():
    global _INSTRUCTIONS
    if _INSTRUCTIONS is None:
        found = []
        for word in range(0x10000):
            insn = decode_encoding(word)
            if insn.op != "illegal":
                found.append((word, insn))
        _INSTRUCTIONS = found
    return _INSTRUCTIONS


def decode_bytes(data):
    words = struct.unpack(f">{len(data) // 2}H", data)
    return decode_encoding(words[0], words[1:])


def load_families():
    loaded = {}
    for name in FAMILY_NAMES:
        module_name = f"{__name__}.{name}"
        try:
            module = importlib.import_module(module_name)
        except ModuleNotFoundError as error:
            if error.name != module_name:
                raise
            continue
        loaded[name] = module
    missing = sorted(
        {insn.op for _, insn in all_instructions() if insn.op not in FAMILY_OF}
    )
    if missing:
        raise RuntimeError(f"decoder ops without a family: {', '.join(missing)}")
    return loaded


_BRANCH_OPS = frozenset({"bra", "bsr", "bcc"})
_EXTENSION_WORDS = {
    "disp": 1, "index": 1, "absw": 1, "absl": 2, "pcdisp": 1, "pcindex": 1,
}
_MEMORY_MODES = frozenset({
    "ind", "postinc", "predec", "disp", "index",
})
_REGISTER_MODES = (
    "dreg", "areg", "ind", "postinc", "predec", "disp", "index",
)
_A7_MODES = frozenset({"areg", "ind", "postinc", "predec", "disp", "index"})
_A7_REQUIRED_MODES = frozenset({"areg", "postinc", "predec"})


def shape_of(insn):
    return (
        insn.op,
        insn.size,
        insn.src.mode if insn.src is not None else None,
        insn.dst.mode if insn.dst is not None else None,
    )


def _a7_operand(operand, modes):
    return (
        operand is not None
        and operand.mode in modes
        and operand.reg == 7
    )


def _a7_name(source, destination):
    if source and destination:
        return "both"
    if source:
        return "src"
    if destination:
        return "dst"
    return None


def a7_variant(insn):
    return _a7_name(
        _a7_operand(insn.src, _A7_MODES),
        _a7_operand(insn.dst, _A7_MODES),
    )


def a7_required_variant(insn):
    return _a7_name(
        _a7_operand(insn.src, _A7_REQUIRED_MODES),
        _a7_operand(insn.dst, _A7_REQUIRED_MODES),
    )


def _shape(insn):
    condition = insn.cond if insn.op in ("bcc", "dbcc", "scc") else None
    branch_length = insn.length if insn.op in _BRANCH_OPS else None
    return shape_of(insn) + (condition, branch_length)


def _register_choice(insn):
    parts = []
    for operand in (insn.src, insn.dst):
        if operand is None:
            continue
        if operand.mode in _REGISTER_MODES:
            parts.append(operand.reg)
            if operand.mode == "index":
                parts.append((operand.xreg, operand.xareg))
    return tuple(parts)


def _same_register(insn):
    src, dst = insn.src, insn.dst
    if src is None or dst is None:
        return False
    if src.mode != dst.mode:
        return False
    if src.mode not in ("dreg", "areg", "postinc", "predec"):
        return False
    return src.reg == dst.reg


def _a7_source(insn):
    return a7_variant(insn) == "src"


def _a7_destination(insn):
    return a7_variant(insn) == "dst"


def _a7_both(insn):
    return a7_variant(insn) == "both"


def _same_base(insn):
    src, dst = insn.src, insn.dst
    if src is None or dst is None:
        return False
    if src.mode not in _MEMORY_MODES or dst.mode not in _MEMORY_MODES:
        return False
    return src.reg == dst.reg


def _choose(items):
    chosen = []
    choices = set()
    for item in items:
        choice = _register_choice(item[1])
        if choice in choices:
            continue
        chosen.append(item)
        choices.add(choice)
        if len(chosen) == 2:
            break
    used = {word for word, _ in chosen}
    for predicate in (
        _same_register,
        _a7_source,
        _a7_destination,
        _a7_both,
        _same_base,
    ):
        if any(predicate(insn) for _, insn in chosen):
            continue
        for word, insn in items:
            if word in used:
                continue
            if predicate(insn):
                chosen.append((word, insn))
                used.add(word)
                break
    return chosen


def _slot_variants(slot):
    kind, operand = slot
    if kind == "branch":
        return [(0x0006,), (0xFFFA,)]
    if kind in ("disp", "pcdisp"):
        return [(0xFFFC,), (0x0008,)]
    if kind == "index":
        word_index = (operand.reg << 12) | 0x00FC
        long_index = (
            0x8000
            | (((operand.reg + 1) % 8) << 12)
            | 0x0800
            | 0x0008
        )
        return [(word_index,), (long_index,)]
    if kind == "pcindex":
        word_index = 0x00FC
        long_index = 0x8000 | (1 << 12) | 0x0800 | 0x0008
        return [(word_index,), (long_index,)]
    if kind == "absw":
        return [(0x8000,), (0x1234,)]
    if kind == "absl":
        return [(0xFFFF, 0x8000), (0x0000, 0x1234)]
    if kind == "imm":
        if operand == 0:
            return [()]
        if operand == 1:
            return [(0x0000,), (0x00FF,), (0x0001,)]
        if operand == 2:
            return [(0x8000, 0x0000), (0x0000, 0x0001)]
    raise RuntimeError(f"no case variants for slot {slot!r}")


def _extension_word_count(insn):
    return insn.length // 2 - 1


def _slots(insn):
    if insn.op in _BRANCH_OPS:
        return [("branch", None)] if insn.length > 2 else []
    if insn.op == "dbcc":
        return [("branch", None)]
    slots = []
    has_immediate = False
    for operand in (insn.src, insn.dst):
        if operand is None:
            continue
        if operand.mode == "imm":
            has_immediate = True
            slots.append(("imm", None))
        elif operand.mode in _EXTENSION_WORDS:
            slots.append((operand.mode, operand))
    modelled = sum(
        _EXTENSION_WORDS[kind] for kind, _ in slots if kind != "imm"
    )
    total = _extension_word_count(insn)
    if total < modelled:
        return []
    immediate_words = total - modelled
    if not has_immediate:
        return slots if immediate_words == 0 else []
    if immediate_words not in (0, 1, 2):
        return []
    return [
        ("imm", immediate_words) if kind == "imm" else (kind, operand)
        for kind, operand in slots
    ]


def _same_instruction(candidate, template):
    if candidate.op != template.op:
        return False
    if candidate.size != template.size:
        return False
    if candidate.length != template.length:
        return False
    for field in ("src", "dst"):
        have = getattr(candidate, field)
        want = getattr(template, field)
        if (have.mode if have is not None else None) != (
            want.mode if want is not None else None
        ):
            return False
    return candidate.cond == template.cond


def _encoding_bytes(word, extensions):
    return b"".join(struct.pack(">H", value) for value in (word, *extensions))


def _add_encoding(encodings, seen, word, extensions):
    data = _encoding_bytes(word, extensions)
    if data in seen:
        return
    seen.add(data)
    encodings.append(data)


def coverage_cases(family, rng):
    groups = {}
    for word, insn in all_instructions():
        if FAMILY_OF.get(insn.op) != family:
            continue
        groups.setdefault(_shape(insn), []).append((word, insn))

    encodings = []
    seen = set()
    for items in groups.values():
        for word, insn in _choose(items):
            if insn.op in _BRANCH_OPS and insn.length == 2:
                for displacement in (0x04, 0xFC):
                    patched = (word & 0xFF00) | displacement
                    candidate = decode_encoding(patched)
                    if _same_instruction(candidate, insn):
                        _add_encoding(encodings, seen, patched, ())
            else:
                variants = [_slot_variants(slot) for slot in _slots(insn)]
                for combination in product(*variants):
                    extensions = tuple(
                        value for part in combination for value in part
                    )
                    candidate = decode_encoding(word, extensions)
                    if not _same_instruction(candidate, insn):
                        continue
                    if len(_encoding_bytes(word, extensions)) != candidate.length:
                        continue
                    _add_encoding(encodings, seen, word, extensions)
    return encodings
