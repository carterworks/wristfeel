"""Which functions may reach the hardware ports C00000-DFFFFF on some caller's path."""

import glob
import json
import os
import re
import struct
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import edges
from m68k.decode import decode

ROM = os.path.join(ROOT, "rom", "ristar.md")
DEFAULT_GEN_DIR = os.path.join(ROOT, "build", "gen")
GEN = DEFAULT_GEN_DIR
FUNCTIONS_JSON = os.path.join(GEN, "functions.json")
RAMCODE = os.path.join(GEN, "ramcode_ff9000.bin")
RAMCODE_BASE = 0xFF9000


DECODER_JOB_ENTRIES = (0x004BBE,)
DECODER_JOB_RANGE = (0x0049CC, 0x004CA6)

FLAG_NAMES = "XNZVC"
X_BIT, N_BIT, Z_BIT, V_BIT, C_BIT = (1 << (32 + i) for i in range(5))
FLAGS = X_BIT | N_BIT | Z_BIT | V_BIT | C_BIT
FLAG_BY_LETTER = {letter.lower(): 1 << (32 + i)
                  for i, letter in enumerate(FLAG_NAMES)}
REGISTERS = (1 << 32) - 1
ALL = REGISTERS | FLAGS
A7 = 1 << 31
POINTER = -1
GROUP_BYTES = ((0x000000FF, 0), (0x0000FF00, 1), (0xFFFF0000, 2))


def d_bits(register, groups=7):
    return groups << (3 * register)


def a_bit(register):
    return 1 << (24 + register)


def groups_of(mask):
    groups = 0
    for byte_mask, index in GROUP_BYTES:
        if mask & byte_mask:
            groups |= 1 << index
    return groups


class LivenessError(Exception):
    pass


# ---------------------------------------------------------------- C effects

LABEL_RE = re.compile(r"\n\s*L_([0-9A-F]{6}): INSN\(0x[0-9A-F]+, \d+\) \{")
REG_RE = re.compile(r"c->(?:([da])\[([0-7])\]|([xnzvc])\b)")
LHS_RE = re.compile(
    r"\s*(c->(?:[da]\[[0-7]\]|[xnzvc]))\s*((?:[-+*/&|^]|<<|>>)?=)(?!=)")
CALL_NAME_RE = re.compile(r"\b([A-Za-z_][A-Za-z0-9_]*)\s*\(")
KNOWN_CALLS = frozenset({
    "rd8", "rd16", "rd32", "wr8", "wr16", "wr32", "m68k_jump",
    "m68k_stack_abandon", "m68k_slot_popped", "m68k_resume", "m68k_get_sr",
    "m68k_set_sr", "if", "while", "for", "switch", "return", "__attribute__",
    "musttail", "m68k_trap", "m68k_trap_unknown", "m68k_irq_in_insn",
    "sizeof", "m68k_refresh_skip", "m68k_muls_extra_cycles",
    "m68k_divu_cycles", "m68k_divs_cycles", "memcmp",
})
TYPE_CASTS = frozenset({
    "uint8_t", "int8_t", "uint16_t", "int16_t", "uint32_t", "int32_t",
    "uint64_t", "int64_t",
})
CONTROL_RE = re.compile(r"\b(goto|return|if|while|for|switch|else)\b")
STOP_CALLS = ("m68k_trap", "m68k_irq_in_insn")
FUNCTION_DEF_RE = re.compile(
    r"(?m)^void ((?:fn|orig)_([0-9A-F]{6}))\(struct cpu \*c\)\s*\{")
TAIL_CALL_RE = re.compile(
    r"__attribute__\s*\(\(\s*musttail\s*\)\)\s*return\s+"
    r"[A-Za-z_][A-Za-z0-9_]*\s*\(c\)\s*;")
GENERATED_CALL_RE = re.compile(r"(fn|hand|ram)_([0-9A-F]{6})\Z")
NON_CALL_NAMES = frozenset({
    "if", "while", "for", "switch", "return", "sizeof", "__attribute__",
    "musttail", "INSN",
})


def register_bits(match):
    kind, number, flag = match.group(1), match.group(2), match.group(3)
    if flag:
        return FLAG_BY_LETTER[flag]
    if kind == "a":
        return a_bit(int(number))
    return d_bits(int(number))


def read_bits(text, match):
    bits = register_bits(match)
    if match.group(1) != "d":
        return bits
    register = int(match.group(2))
    before = text[:match.start()].rstrip()
    after = text[match.end():]
    masked = re.match(r"\s*&\s*0x([0-9A-Fa-f]+)u?\s*[);,]", after)
    if masked and (before.endswith("(") or before.endswith("=")):
        return d_bits(register, groups_of(int(masked.group(1), 16)))
    cast = re.search(r"\(u?int(8|16)_t\)(\()?$", before)
    if cast and (not cast.group(2) or re.match(r"\s*\)", after)):
        return d_bits(register, 1 if cast.group(1) == "8" else 3)
    return bits


def split_statements(text):
    statements = []
    depth = 0
    paren = 0
    start = 0
    index = 0
    while index < len(text):
        char = text[index]
        if char == "(":
            paren += 1
        elif char == ")":
            paren -= 1
        elif paren == 0 and char in "{};":
            piece = text[start:index].strip()
            if piece:
                statements.append((piece, depth))
            if char == "{":
                depth += 1
            elif char == "}":
                depth -= 1
            start = index + 1
        index += 1
    piece = text[start:].strip()
    if piece:
        statements.append((piece, depth))
    return statements


class Effects:
    __slots__ = ("events", "may_write", "unknown", "stops")

    def __init__(self):
        self.events = []
        self.may_write = 0
        self.unknown = []
        self.stops = False

    def backward(self, live):
        for kind, bits in reversed(self.events):
            if kind == "kill":
                live &= ~bits
            else:
                live |= bits
        return live

    def forward_kill(self, written):
        for kind, bits in self.events:
            if kind == "kill":
                written |= bits
        return written


def c_effects(text):
    effects = Effects()
    text = re.sub(r"(?m)^\s*#.*$", "", text)
    conditional = False
    for statement, depth in split_statements(text):
        uses = 0
        kills = 0
        must = depth == 0 and not conditional
        if re.match(r"(if|while|for|switch|else)\b", statement):
            must = False
        rest = statement
        targets = []
        while True:
            lhs = LHS_RE.match(rest)
            if not lhs or rest.startswith("c->pc") or rest.startswith("c->pending"):
                break
            targets.append((lhs.group(1), lhs.group(2)))
            rest = rest[lhs.end():]
        for name in CALL_NAME_RE.findall(rest):
            if name in KNOWN_CALLS or name in TYPE_CASTS:
                if name in STOP_CALLS:
                    effects.stops = True
                continue
            if re.match(r"fn_[0-9A-F]{6}$", name):
                continue
            effects.unknown.append(name)
        if "m68k_get_sr(" in rest:
            uses |= FLAGS
        if "m68k_set_sr(" in rest:
            kills |= FLAGS
            effects.may_write |= FLAGS
        passthrough = None
        if len(targets) == 1 and targets[0][1] == "=":
            target = targets[0][0]
            merge = re.match(r"\s*\(\s*" + re.escape(target)
                             + r"\s*&\s*0x([0-9A-Fa-f]+)u?\s*\)\s*\|", rest)
            if merge and target.startswith("c->d["):
                register = int(target[5])
                kept = int(merge.group(1), 16)
                written = d_bits(register, groups_of(~kept & 0xFFFFFFFF))
                passthrough = merge.start(0) + rest[merge.start(0):].index("c->")
                targets = [(target, "merge", written)]
        for match in REG_RE.finditer(rest):
            if passthrough is not None and match.start() == passthrough:
                continue
            uses |= read_bits(rest, match)
        for target in targets:
            name, operator = target[0], target[1]
            match = REG_RE.match(name)
            bits = target[2] if operator == "merge" else register_bits(match)
            if operator not in ("=", "merge"):
                uses |= register_bits(match)
            effects.may_write |= bits
            kills |= bits
        if uses:
            effects.events.append(("use", uses))
        if kills and must:
            effects.events.append(("kill", kills))
        if CONTROL_RE.search(statement):
            conditional = True
    if effects.unknown or effects.stops:
        effects.events.insert(0, ("use", ALL))
    return effects


def load_blocks():
    blocks = {}
    for path in sorted(glob.glob(os.path.join(GEN, "gen_[0-9]*.c"))):
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
        for match in LABEL_RE.finditer(text):
            start = match.end()
            depth = 1
            index = start
            while depth:
                char = text[index]
                if char == "{":
                    depth += 1
                elif char == "}":
                    depth -= 1
                index += 1
            blocks.setdefault(int(match.group(1), 16), text[start:index - 1])
    return blocks


CALL_SPLIT_RE = re.compile(
    r"(?m)^\s*(?:fn_[0-9A-F]{6}|m68k_jump)\(c\);\s*$")


def call_prefix(block):
    match = CALL_SPLIT_RE.search(block)
    if not match:
        raise LivenessError("call block without a call statement")
    return block[:match.start()]


def mask_generated_c(text):
    def blank(match):
        return re.sub(r"[^\n]", " ", match.group(0))
    text = re.sub(r"(?m)^\s*#.*$", blank, text)
    text = re.sub(r"/\*.*?\*/", blank, text, flags=re.S)
    text = re.sub(r"//[^\n]*", blank, text)
    text = re.sub(r'"(?:\\.|[^"\\])*"', blank, text)
    return re.sub(r"'(?:\\.|[^'\\])*'", blank, text)


_KNOWN_GENERATED_CALLS = {}


def generated_call_known(name):
    match = GENERATED_CALL_RE.match(name)
    if not match:
        return False
    kind, digits = match.group(1), match.group(2)
    cache = _KNOWN_GENERATED_CALLS.get(FUNCTIONS_JSON)
    if cache is None:
        entries = {item.entry for item in read_functions()}
        replacement_addresses = set()
        replacement_symbols = set()
        path = os.path.join(ROOT, "src", "game", "replacements.txt")
        try:
            with open(path, "r", encoding="utf-8") as handle:
                for line in handle:
                    fields = line.split()
                    if not fields or fields[0].startswith("#"):
                        continue
                    if len(fields) >= 2:
                        replacement_symbols.add(fields[1])
                        try:
                            replacement_addresses.add(int(fields[0], 16))
                        except ValueError:
                            pass
        except OSError:
            pass
        cache = (entries, replacement_addresses, replacement_symbols)
        _KNOWN_GENERATED_CALLS[FUNCTIONS_JSON] = cache
    entries, replacement_addresses, replacement_symbols = cache
    if kind == "fn":
        address = int(digits, 16)
        return address in entries or address in replacement_addresses
    return name in replacement_symbols


def is_known_call_name(name):
    if name in KNOWN_CALLS or name in TYPE_CASTS or name == "INSN":
        return True
    return generated_call_known(name)


def unknown_names_in(masked, base_offset=0):
    found = []
    for match in CALL_NAME_RE.finditer(masked):
        name = match.group(1)
        if is_known_call_name(name):
            continue
        found.append((base_offset + match.start(1), name))
    return found


def call_names_in(masked):
    masked = TAIL_CALL_RE.sub(lambda match: " " * len(match.group(0)), masked)
    names = set()
    for match in CALL_NAME_RE.finditer(masked):
        name = match.group(1)
        if name in NON_CALL_NAMES or name in TYPE_CASTS:
            continue
        names.add(name)
    return tuple(sorted(names))


def load_block_copies():
    copies = defaultdict(list)
    for path in sorted(glob.glob(os.path.join(GEN, "gen_[0-9]*.c"))):
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
        for match in LABEL_RE.finditer(text):
            start = match.end()
            depth = 1
            index = start
            while depth:
                char = text[index]
                if char == "{":
                    depth += 1
                elif char == "}":
                    depth -= 1
                index += 1
            line = text.count("\n", 0, match.start()) + 1
            copies[int(match.group(1), 16)].append(
                (path, line, text[start:index - 1]))
    return copies


def block_effect_signature(block):
    masked = mask_generated_c(block)
    effects = c_effects(masked)
    reads = 0
    for kind, bits in effects.events:
        if kind == "use":
            reads |= bits
    return reads, effects.may_write, call_names_in(masked)


def scan_copy_conflicts(copies=None):
    if copies is None:
        copies = load_block_copies()
    conflicts = []
    for addr, items in sorted(copies.items()):
        if len(items) < 2:
            continue
        grouped = {}
        for path, line, block in items:
            signature = block_effect_signature(block)
            grouped.setdefault(signature, []).append((path, line))
        if len(grouped) > 1:
            fields = [name for index, name in enumerate(
                ("reads", "writes", "calls"))
                if len({signature[index] for signature in grouped}) > 1]
            conflicts.append((addr, fields, len(grouped)))
    return conflicts


def scan_source_unknowns():
    found = []
    seen = set()
    for path in sorted(glob.glob(os.path.join(GEN, "gen_[0-9]*.c"))):
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
        masked = mask_generated_c(text)

        def add_region(start, end, addr):
            for offset, name in unknown_names_in(masked[start:end], start):
                key = (path, offset, name)
                if key in seen:
                    continue
                seen.add(key)
                line = text.count("\n", 0, offset) + 1
                found.append((addr, [name], path, line))

        for match in LABEL_RE.finditer(text):
            start = match.end()
            depth = 1
            index = start
            while depth:
                char = text[index]
                if char == "{":
                    depth += 1
                elif char == "}":
                    depth -= 1
                index += 1
            add_region(start, index - 1, int(match.group(1), 16))
        for match in FUNCTION_DEF_RE.finditer(text):
            start = match.end()
            depth = 1
            index = start
            while depth:
                char = text[index]
                if char == "{":
                    depth += 1
                elif char == "}":
                    depth -= 1
                index += 1
            add_region(start, index - 1, int(match.group(2), 16))
    return [(addr, names) for addr, names, _path, _line in found]


# ---------------------------------------------------------------- program

class Function:
    __slots__ = ("entry", "record", "addresses", "succ", "calls", "exits",
                 "effects", "may_write", "reasons", "stack_regular",
                 "has_rts", "insn_count", "pointer")

    def __init__(self, record):
        self.entry = record["address"]
        self.record = record
        self.addresses = [item["address"] for item in record["instructions"]]
        self.insn_count = len(self.addresses)
        self.succ = defaultdict(list)
        for edge in record["edges"]:
            self.succ[edge["from"]].append(edge["to"])
        self.calls = {item["site"]: item for item in record["calls"]}
        self.exits = defaultdict(list)
        for item in record["exits"]:
            self.exits[item["site"]].append(item)
        self.effects = {}
        self.may_write = 0
        self.reasons = []
        self.pointer = None
        self.stack_regular = True
        self.has_rts = any(item["kind"] == "rts" for item in record["exits"])


def stack_regular(rom, function):
    insns = {}
    for addr in function.addresses:
        try:
            insns[addr] = decode(rom, addr)
        except Exception:
            return False
    delta = {function.entry: 0}
    work = [function.entry]
    while work:
        addr = work.pop()
        insn = insns[addr]
        depth = delta[addr]
        change = stack_change(insn, depth)
        if change is None:
            return False
        after = depth + change
        for item in function.exits.get(addr, ()):
            if item["kind"] == "rts":
                if depth != 0:
                    return False
            elif item["kind"] in ("tail", "jump") and after != 0:
                return False
        for target in function.succ.get(addr, ()):
            if target not in insns:
                continue
            if target in delta:
                if delta[target] != after:
                    return False
                continue
            delta[target] = after
            work.append(target)
    return True


def stack_change(insn, depth):
    op = insn.op
    size = insn.size or 2
    step = 2 if size == 1 else size
    change = 0
    for operand, is_dst in ((insn.src, False), (insn.dst, True)):
        if operand is None:
            continue
        mode = operand.mode
        if mode in ("ind", "postinc", "predec", "disp", "index") \
                and operand.reg == 7:
            if mode == "predec":
                change -= step
            elif mode == "postinc":
                change += step
            elif is_dst and op not in ("cmp", "cmpi", "tst", "btst"):
                offset = operand.disp if mode == "disp" else 0
                if mode == "index" or depth + offset >= 0:
                    return None
        if mode == "index" and operand.xareg and operand.xreg == 7:
            return None
    if op == "movem":
        count = len(insn.extra["regs"])
        operand = insn.dst if insn.extra["to_mem"] else insn.src
        if operand.reg == 7 and operand.mode in ("predec", "postinc"):
            unit = 4 if insn.size == 4 else 2
            return -count * unit if operand.mode == "predec" else count * unit
        if operand.reg == 7 and insn.extra["to_mem"]:
            return None
        if not insn.extra["to_mem"] and 15 in insn.extra["regs"]:
            return None
        return 0
    if op == "pea":
        return change - 4
    if op in ("jsr", "bsr"):
        return change
    dst = insn.dst
    if dst is not None and dst.mode == "areg" and dst.reg == 7:
        if op in ("addq", "subq", "adda", "suba", "add", "sub") and \
                insn.src is not None and insn.src.mode == "imm":
            value = insn.src.value
            if value & 0x80000000:
                value -= 1 << 32
            return change + (value if op.startswith("add") else -value)
        if op == "lea" and insn.src.mode == "disp" and insn.src.reg == 7:
            return insn.src.disp
        if op in ("cmp", "cmpa"):
            return change
        return None
    if op in ("exg", "link", "unlk", "move_usp"):
        for operand in (insn.src, insn.dst):
            if operand is not None and operand.mode == "areg" \
                    and operand.reg == 7:
                return None
        if op in ("link", "unlk"):
            return None
    return change


def read_functions():
    with open(FUNCTIONS_JSON, "r", encoding="utf-8") as handle:
        return [Function(record) for record in json.load(handle)["functions"]]


def word_values(data, base):
    found = defaultdict(list)
    for offset in range(0, len(data) - 3, 2):
        found[struct.unpack_from(">I", data, offset)[0]].append(base + offset)
    return found


def sext16(value):
    value &= 0xFFFF
    return value - 0x10000 if value & 0x8000 else value


def submasks(mask):
    value = mask
    while True:
        yield value
        if value == 0:
            return
        value = (value - 1) & mask


class Program:
    def __init__(self, rom, widen_tables=True):
        self.rom = rom
        self.functions = {item.entry: item for item in read_functions()}
        self.blocks = load_blocks()
        self.owners = defaultdict(list)
        for function in self.functions.values():
            for addr in function.addresses:
                self.owners[addr].append(function.entry)
        self.site_targets = defaultdict(set)
        self.site_open = set()
        self.observed_targets = set()
        self.table_targets = set()
        for site, (_bases, targets) in edges.tables().items():
            if site in self.owners:
                self.site_targets[site] |= targets
                self.table_targets |= targets
        for site, targets in edges.observed().items():
            self.site_open.add(site)
            self.observed_targets |= targets
        self.insns = {}
        self.recovered_targets = {site: set(targets)
                                  for site, targets in self.site_targets.items()}
        self.table_reach = self._table_reach()
        if widen_tables:
            for site, reach in self.table_reach.items():
                self.site_targets[site] |= reach
        self._address_taken()
        self._effects()
        self._intrinsic()

    # ------------------------------------------------------------ table bounds

    def _straight_before(self, function, addr, count):
        preds = defaultdict(set)
        for edge in function.record["edges"]:
            preds[edge["to"]].add(edge["from"])
        ordered = sorted(function.addresses)
        found = []
        index = ordered.index(addr)
        while index > 0 and len(found) < count:
            previous = ordered[index - 1]
            if preds.get(ordered[index], set()) != {previous}:
                break
            found.append(previous)
            index -= 1
        return found

    def _index_offsets(self, function, addr, xreg, xlong):
        window = None
        if xlong:
            return None
        shift = 0
        for previous in self._straight_before(function, addr, 8):
            insn = self.insns.get(previous) or decode(self.rom, previous)
            dst = insn.dst
            if insn.op in ("movem", "exg"):
                return window
            if dst is None or dst.mode != "dreg" or dst.reg != xreg:
                continue
            src = insn.src
            if (insn.op == "add" and insn.size >= 2 and src is not None
                    and src.mode == "dreg" and src.reg == xreg):
                shift += 1
                continue
            if (insn.op in ("lsl", "asl") and insn.size >= 2
                    and src is not None and src.mode == "imm"):
                shift += src.value
                continue
            if (insn.op == "andi" and insn.size >= 2 and src is not None
                    and src.mode == "imm"):
                return sorted({sext16(value << shift)
                               for value in submasks(src.value & 0xFFFF)})
            return window
        return window

    def _table_reach(self):
        entries = {entry for entry, function in self.functions.items()
                   if not function.record["ram"]}
        self.table_assumed = set()
        reach = {}

        def word(addr):
            return struct.unpack(">H", self.rom[addr:addr + 2])[0] \
                if 0 <= addr and addr + 2 <= len(self.rom) else None

        def long(addr):
            return struct.unpack(">I", self.rom[addr:addr + 4])[0] \
                if 0 <= addr and addr + 4 <= len(self.rom) else None

        for site, recovered in self.recovered_targets.items():
            owner = self.owners.get(site)
            if not owner:
                continue
            function = self.functions[owner[0]]
            insn = decode(self.rom, site)
            ea = insn.src
            targets = None
            if ea is not None and ea.mode == "pcindex" and not ea.xareg:
                offsets = self._index_offsets(function, site, ea.xreg, ea.xlong)
                if offsets is not None:
                    targets = {(ea.value + offset) & 0xFFFFFF
                               for offset in offsets}
            elif ea is not None and ea.mode == "ind":
                targets = self._loaded_reach(function, site, ea.reg, word, long)
            if targets is None:
                self.table_assumed.add(site)
                continue
            extra = (targets & entries) - recovered
            if extra:
                reach[site] = extra
        return reach

    def _loaded_reach(self, function, site, areg, word, long):
        before = self._straight_before(function, site, 4)
        insns = [self.insns.get(addr) or decode(self.rom, addr)
                 for addr in before]
        if len(insns) < 2:
            return None
        load = insns[0]
        kind = None
        base_index = 1
        if (load.op == "movea" and load.size == 4 and load.dst.reg == areg
                and load.src.mode == "index" and load.src.reg == areg):
            kind, index = "long", load.src
        elif (load.op == "adda" and load.size == 2 and load.dst.reg == areg
                and load.src.mode == "index" and load.src.reg == areg):
            kind, index = "word", load.src
        elif (load.op == "adda" and load.size == 2 and load.dst.reg == areg
                and load.src.mode == "dreg" and len(insns) >= 3
                and insns[1].op == "move" and insns[1].size == 2
                and insns[1].dst.mode == "dreg"
                and insns[1].dst.reg == load.src.reg
                and insns[1].src.mode == "index"
                and insns[1].src.reg == areg):
            kind, index, base_index = "word", insns[1].src, 2
        else:
            return None
        if index.xareg:
            return None
        lea = insns[base_index] if base_index < len(insns) else None
        if (lea is None or lea.op != "lea" or lea.dst.reg != areg
                or lea.src.mode not in ("pcdisp", "absl", "absw")):
            return None
        base = lea.src.value & 0xFFFFFF
        offsets = self._index_offsets(function, before[base_index - 1]
                                      if base_index > 1 else before[0],
                                      index.xreg, index.xlong)
        if offsets is None:
            return None
        targets = set()
        for offset in offsets:
            at = base + index.disp + offset
            if kind == "long":
                value = long(at)
                if value is not None:
                    targets.add(value & 0xFFFFFF)
            else:
                value = word(at)
                if value is not None:
                    targets.add((base + sext16(value)) & 0xFFFFFF)
        return targets

    def _address_taken(self):
        code = set()
        operands = defaultdict(set)
        for function in self.functions.values():
            if function.record["ram"]:
                continue
            for addr in function.addresses:
                try:
                    insn = decode(self.rom, addr)
                except Exception:
                    continue
                self.insns[addr] = insn
                code.update(range(addr, addr + insn.length))
                for operand in (insn.src, insn.dst):
                    if operand is None:
                        continue
                    if operand.mode in ("absw", "absl", "pcdisp", "imm"):
                        value = operand.value & 0xFFFFFF
                        if insn.op in ("jsr", "jmp") and operand.mode in (
                                "absw", "absl", "pcdisp"):
                            continue
                        operands[value].add(addr)
        values = word_values(self.rom, 0)
        if os.path.exists(RAMCODE):
            with open(RAMCODE, "rb") as handle:
                for value, places in word_values(handle.read(),
                                                 RAMCODE_BASE).items():
                    values[value].extend(places)
        self.address_taken = {}
        for entry in self.functions:
            places = [place for place in values.get(entry, ())
                      if place not in code and place + 2 not in code]
            places.extend(operands.get(entry, ()))
            if places:
                self.address_taken[entry] = sorted(set(places))

    def _effects(self):
        for function in self.functions.values():
            if function.record["ram"]:
                continue
            for addr in function.addresses:
                block = self.blocks.get(addr)
                if block is None:
                    raise LivenessError("no translated block for %06X" % addr)
                text = call_prefix(block) if addr in function.calls else block
                effects = c_effects(text)
                function.effects[addr] = effects
                function.may_write |= effects.may_write
        self.unknown_blocks = scan_source_unknowns()
        self.copy_conflicts = scan_copy_conflicts()

    def _intrinsic(self):
        job = self.reachable(DECODER_JOB_ENTRIES)
        for function in self.functions.values():
            entry = function.entry
            reasons = function.reasons
            if function.record["ram"]:
                reasons.append("RAM code")
                continue
            if entry in self.address_taken:
                function.pointer = "address taken at %06X" \
                    % self.address_taken[entry][0]
            elif entry in self.observed_targets:
                function.pointer = "target of an observed indirect site"
            if entry in job or any(
                    DECODER_JOB_RANGE[0] <= addr < DECODER_JOB_RANGE[1]
                    for addr in function.addresses):
                reasons.append("decoder job (interrupt saves its registers)")
            if any(item["kind"] == "rte" for item in function.record["exits"]):
                reasons.append("interrupt handler")
            function.stack_regular = stack_regular(self.rom, function)
            if not function.stack_regular:
                reasons.append("moves its return address or rewrites A7")

    def reachable(self, roots):
        seen = set()
        work = list(roots)
        while work:
            entry = work.pop()
            if entry in seen or entry not in self.functions:
                continue
            seen.add(entry)
            function = self.functions[entry]
            for call in function.calls.values():
                if call["target"] == "indirect":
                    work.extend(self.site_targets.get(call["site"], ()))
                else:
                    work.append(call["target"])
            for items in function.exits.values():
                for item in items:
                    if item.get("target") is not None:
                        work.append(item["target"])
                    if item["kind"] == "jump":
                        work.extend(self.site_targets.get(item["site"], ()))
        return seen

    def open_site(self, site):
        return site in self.site_open or not self.site_targets.get(site)

    def opaque(self, entry):
        function = self.functions.get(entry)
        return (function is None or function.record["ram"]
                or not function.stack_regular)

    # ------------------------------------------------------------ summaries

    def summaries(self):
        gen = {entry: 0 for entry in self.functions}
        kill = {entry: ALL for entry in self.functions}
        for entry in self.functions:
            if self.opaque(entry):
                gen[entry] = ALL
                kill[entry] = 0
        changed = True
        while changed:
            changed = False
            for entry, function in self.functions.items():
                if self.opaque(entry):
                    continue
                new_gen = self.live_in(function, 0, gen, kill)[entry]
                new_kill = self.must_kill(function, kill)
                if new_gen != gen[entry] or new_kill != kill[entry]:
                    gen[entry] = new_gen | gen[entry]
                    kill[entry] = new_kill & kill[entry]
                    changed = True
        self.gen, self.kill = gen, kill

    def call_live(self, site, call, after, gen, kill):
        if call["target"] == "indirect":
            targets = self.site_targets.get(site)
            if not targets or site in self.site_open:
                return ALL
        else:
            targets = (call["target"],)
        live = 0
        for target in targets:
            if self.opaque(target):
                return ALL
            live |= gen[target] | (after & ~kill[target])
        return live | A7

    def exit_live(self, function, item, live_out, gen, kill):
        kind = item["kind"]
        if kind == "rts":
            return live_out | A7
        if kind == "rte":
            return REGISTERS
        if kind == "tail":
            target = item["target"]
            if target not in self.functions or self.opaque(target):
                return ALL
            return gen[target] | (live_out & ~kill[target]) | A7
        if kind == "jump" and item.get("target") is None:
            site = item["site"]
            targets = self.site_targets.get(site)
            if not targets or site in self.site_open:
                return ALL
            live = 0
            for target in targets:
                if target not in self.functions or self.opaque(target):
                    return ALL
                live |= gen[target] | (live_out & ~kill[target])
            return live | A7
        return ALL

    def live_in(self, function, live_out, gen, kill, sink=None):
        order = list(reversed(function.addresses))
        live = {addr: 0 for addr in function.addresses}
        changed = True
        while changed:
            changed = False
            for addr in order:
                out = 0
                for target in function.succ.get(addr, ()):
                    out |= live.get(target, ALL)
                for item in function.exits.get(addr, ()):
                    out |= self.exit_live(function, item, live_out, gen, kill)
                call = function.calls.get(addr)
                if call is not None:
                    after = live.get(call["return"], ALL)
                    out = self.call_live(addr, call, after, gen, kill)
                value = function.effects[addr].backward(out) | A7
                if value != live[addr]:
                    live[addr] = value
                    changed = True
        if sink is not None:
            for addr in function.addresses:
                call = function.calls.get(addr)
                if call is not None:
                    after = live.get(call["return"], ALL)
                    if call["target"] == "indirect":
                        for target in self.site_targets.get(addr, ()):
                            sink(target, after)
                        if self.open_site(addr):
                            sink(POINTER, after)
                    else:
                        sink(call["target"], after)
                for item in function.exits.get(addr, ()):
                    if item["kind"] == "tail":
                        sink(item["target"], live_out)
                    elif item["kind"] == "jump" and item.get("target") is None:
                        for target in self.site_targets.get(addr, ()):
                            sink(target, live_out)
                        if self.open_site(addr):
                            sink(POINTER, live_out)
        return live

    def must_kill(self, function, kill):
        written = {function.entry: 0}
        order = list(function.addresses)
        exits = ALL
        changed = True
        state = {}
        while changed:
            changed = False
            for addr in order:
                if addr not in written:
                    continue
                value = function.effects[addr].forward_kill(written[addr])
                call = function.calls.get(addr)
                if call is not None:
                    if call["target"] == "indirect":
                        targets = self.site_targets.get(addr) or ()
                        if not targets or addr in self.site_open:
                            add = 0
                        else:
                            add = ALL
                            for target in targets:
                                add &= kill.get(target, 0)
                    else:
                        add = kill.get(call["target"], 0)
                    value |= add
                state[addr] = value
                for target in function.succ.get(addr, ()):
                    if target not in written:
                        written[target] = value
                        changed = True
                    elif written[target] & value != written[target]:
                        written[target] &= value
                        changed = True
        for addr, items in function.exits.items():
            if addr not in state:
                continue
            for item in items:
                value = state[addr]
                if item["kind"] == "tail" and item["target"] in kill:
                    value |= kill[item["target"]]
                exits &= value
        return exits if function.exits else 0

    # ------------------------------------------------------------ live-out

# ---------------------------------------------------------------- hardware

HARDWARE_FIRST = 0xA00000
HARDWARE_END = 0xE00000
NO_ACCESS_OPS = frozenset({"lea", "pea", "jmp", "jsr"})
INDIRECT_MODES = frozenset({"ind", "postinc", "predec", "disp", "index"})
UNKNOWN = "unknown"
SAFE = "memory"
HARDWARE = "hardware"
TOP = frozenset({UNKNOWN})
STACK = frozenset({SAFE})


def is_hardware(value):
    return HARDWARE_FIRST <= (value & 0xFFFFFF) < HARDWARE_END


def classes(value):
    if value is None:
        return frozenset()
    if isinstance(value, int):
        return frozenset({HARDWARE if is_hardware(value) else SAFE})
    return value


def join_value(left, right):
    if left is None:
        return right
    if right is None or left == right:
        return left
    return classes(left) | classes(right)


def offset_value(value, delta, small=True):
    if isinstance(value, int):
        return (value + delta) & 0xFFFFFFFF
    if value is None:
        return value
    if not small and SAFE in value:
        return (value - {SAFE}) | {UNKNOWN}
    return value


def address_transfer(insn, state):
    state = list(state)
    op, src, dst = insn.op, insn.src, insn.dst

    def value_of(operand):
        if operand is None:
            return TOP
        if operand.mode == "imm":
            return operand.value & 0xFFFFFFFF
        if operand.mode == "areg":
            return state[operand.reg]
        return TOP

    def effective(operand):
        mode = operand.mode
        if mode in ("absw", "absl", "pcdisp"):
            return operand.value & 0xFFFFFFFF
        if mode == "ind":
            return state[operand.reg]
        if mode == "disp":
            return offset_value(state[operand.reg], operand.disp)
        if mode == "index":
            return offset_value(state[operand.reg], 0, not operand.xlong)
        return TOP

    for operand in (src, dst):
        if operand is not None and operand.mode in ("postinc", "predec"):
            state[operand.reg] = offset_value(state[operand.reg], 0)
    if dst is not None and dst.mode == "areg":
        register = dst.reg
        if op == "movea":
            state[register] = value_of(src)
        elif op == "lea":
            state[register] = effective(src)
        elif op in ("adda", "suba", "addq", "subq", "add", "sub"):
            if src is not None and src.mode == "imm":
                delta = src.value if op.startswith("add") else -src.value
                state[register] = offset_value(state[register], delta)
            elif src is not None and src.mode == "dreg" and insn.size == 2:
                state[register] = offset_value(state[register], 0)
            else:
                state[register] = TOP
        elif op not in ("cmp", "cmpa"):
            state[register] = TOP
    if op == "exg":
        for operand in (src, dst):
            if operand.mode == "areg":
                state[operand.reg] = TOP
    if op == "movem" and not insn.extra["to_mem"]:
        for register in insn.extra["regs"]:
            if register >= 8:
                state[register - 8] = TOP
    if op in ("link", "unlk", "move_usp"):
        for operand in (src, dst):
            if operand is not None and operand.mode == "areg":
                state[operand.reg] = TOP
    state[7] = STACK
    return state


def access_class(insn, state):
    if insn.op in NO_ACCESS_OPS:
        return SAFE, ""
    verdict, why = SAFE, ""
    for operand in (insn.src, insn.dst):
        if operand is None:
            continue
        if operand.mode in ("absw", "absl"):
            if is_hardware(operand.value):
                return HARDWARE, "absolute %06X" % (operand.value & 0xFFFFFF)
        elif operand.mode in INDIRECT_MODES and operand.reg != 7:
            value = state[operand.reg]
            if operand.mode in ("disp", "index") and isinstance(value, int):
                value = offset_value(value, operand.disp)
            kinds = classes(value)
            if HARDWARE in kinds:
                return HARDWARE, "a%d=%s" % (operand.reg, (
                    "%06X" % (value & 0xFFFFFF) if isinstance(value, int)
                    else "a hardware address from a caller"))
            if UNKNOWN in kinds or not kinds:
                verdict, why = UNKNOWN, "a%d not proven RAM or ROM" \
                    % operand.reg
    return verdict, why


def hardware_analysis(program):
    may_write = {entry: function.may_write
                 for entry, function in program.functions.items()}
    changed = True
    while changed:
        changed = False
        for entry, function in program.functions.items():
            bits = may_write[entry]
            for call in function.calls.values():
                targets = (program.site_targets.get(call["site"], ())
                           if call["target"] == "indirect"
                           else (call["target"],))
                if call["target"] == "indirect" and \
                        program.open_site(call["site"]):
                    bits |= REGISTERS
                for target in targets:
                    bits |= may_write.get(target, REGISTERS)
            if bits != may_write[entry]:
                may_write[entry] = bits
                changed = True
    top = [TOP] * 7 + [STACK]
    entry_state = {}
    for entry, function in program.functions.items():
        open_entry = (function.reasons or function.pointer
                      or function.record["ram"])
        entry_state[entry] = list(top) if open_entry else [None] * 7 + [STACK]
    states = {}
    exit_state = {entry: [None] * 8 for entry in program.functions}
    callers = defaultdict(set)
    for entry, function in program.functions.items():
        for call in function.calls.values():
            if call["target"] != "indirect":
                callers[call["target"]].add(entry)
            for target in program.site_targets.get(call["site"], ()):
                callers[target].add(entry)

    def returned(targets, written, before):
        values = list(before)
        for register in range(7):
            if not written & a_bit(register):
                continue
            value = None
            for target in targets:
                if target not in exit_state or program.opaque(target):
                    value = TOP
                    break
                value = join_value(value, exit_state[target][register])
            values[register] = TOP if value is None else value
        values[7] = STACK
        return values

    def run(function):
        entry = function.entry
        at = {entry: entry_state[entry]}
        work = [entry]
        while work:
            addr = work.pop()
            insn = program.insns.get(addr)
            if insn is None:
                after = list(top)
            else:
                after = address_transfer(insn, at[addr])
            call = function.calls.get(addr)
            if call is not None:
                targets = (program.site_targets.get(addr, ())
                           if call["target"] == "indirect"
                           else (call["target"],))
                for target in targets:
                    if target in entry_state:
                        merged = [join_value(left, right) for left, right
                                  in zip(entry_state[target], at[addr])]
                        merged[7] = STACK
                        if merged != entry_state[target]:
                            entry_state[target] = merged
                            pending.add(target)
                if call["target"] == "indirect" and program.open_site(addr):
                    after = list(top)
                else:
                    written = 0
                    for target in targets or (None,):
                        written |= may_write.get(target, REGISTERS)
                    after = returned(targets, written, after)
            for item in function.exits.get(addr, ()):
                targets = ()
                if item["kind"] == "rts":
                    merged = [join_value(left, right) for left, right
                              in zip(exit_state[entry], at[addr])]
                    if merged != exit_state[entry]:
                        exit_state[entry] = merged
                        pending.update(callers[entry])
                if item["kind"] == "tail":
                    targets = (item["target"],)
                elif item["kind"] == "jump" and item.get("target") is None:
                    targets = program.site_targets.get(addr, ())
                for target in targets:
                    if target in entry_state:
                        merged = [join_value(left, right) for left, right
                                  in zip(entry_state[target], after)]
                        merged[7] = STACK
                        if merged != entry_state[target]:
                            entry_state[target] = merged
                            pending.add(target)
            for target in function.succ.get(addr, ()):
                old = at.get(target)
                merged = after if old is None else [
                    join_value(left, right) for left, right in zip(old, after)]
                if merged != old:
                    at[target] = merged
                    work.append(target)
        states[entry] = at

    pending = set(program.functions)
    while pending:
        batch = sorted(pending)
        pending.clear()
        for entry in batch:
            function = program.functions[entry]
            if function.record["ram"]:
                continue
            run(function)
    result = {}
    for entry, function in program.functions.items():
        if function.record["ram"]:
            result[entry] = (UNKNOWN, [(entry, UNKNOWN, "RAM code")])
            continue
        sites = []
        at = states.get(entry, {})
        for addr in function.addresses:
            insn = program.insns.get(addr)
            if insn is None:
                sites.append((addr, UNKNOWN, "not decoded"))
                continue
            state = at.get(addr)
            if state is None:
                state = list(top)
            state = [TOP if value is None else value for value in state]
            kind, why = access_class(insn, state)
            if kind != SAFE:
                sites.append((addr, kind, why))
        verdict = SAFE
        if any(kind == HARDWARE for _addr, kind, _why in sites):
            verdict = HARDWARE
        elif sites:
            verdict = UNKNOWN
        result[entry] = (verdict, sites)
    return result


# ---------------------------------------------------------------- outputs


def hardware_text(verdict, sites):
    if not sites:
        return "hw=no"
    listed = ",".join("%06X" % addr for addr, _kind, _why in sites[:8])
    deciding = next((why for _addr, kind, why in sites if kind == verdict),
                    sites[0][2])
    return "hw=%s:%s(%s)" % ("yes" if verdict == HARDWARE else "unknown",
                             listed, deciding.replace(" ", "_"))


def table():
    path = os.path.join(GEN, "hardware.txt")
    newest = max(map(os.path.getmtime, (*edges.INPUTS, __file__)))
    if not os.path.exists(path) or os.path.getmtime(path) < newest:
        program = Program(load_rom())
        verdicts = hardware_analysis(program)
        if program.unknown_blocks or program.copy_conflicts:
            raise RuntimeError("unmodelled calls in the translation: %s %s"
                               % (program.unknown_blocks, program.copy_conflicts))
        write_atomic(path, ["%06X %s" % (entry, hardware_text(*verdicts[entry]))
                            for entry in sorted(program.functions)])
    with open(path, encoding="utf-8") as handle:
        return {int(line[:6], 16): line[7:].strip()[len("hw="):] for line in handle}


def load_rom():
    with open(ROM, "rb") as handle:
        return handle.read()


def write_atomic(path, lines):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    temporary = path + ".tmp"
    with open(temporary, "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines) + "\n")
    os.replace(temporary, path)


# ---------------------------------------------------------------- poisoning


