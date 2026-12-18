#!/usr/bin/env python3
"""liveness: registers and condition codes live at each function's exit.

The use and definition of every instruction are read from the translated C
(build/gen/gen_*.c), the control flow and calls from build/gen/functions.json,
the table and observed indirect edges from build/analysis/callgraph.json.  A
function's live-out is what any context that receives control from its RTS
can read before writing it; contexts that cannot be enumerated make every
register and flag live.  docs/notes/liveness.md gives the soundness argument.

    python3 tools/liveness.py table [--out PATH] [--report PATH]
    python3 tools/liveness.py show ADDR [ADDR ...]
    python3 tools/liveness.py self-test
"""

import argparse
import glob
import json
import os
import re
import struct
import sys
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "tools"))

from m68k.decode import decode

ROM = os.path.join(ROOT, "rom", "ristar.md")
DEFAULT_GEN_DIR = os.path.join(ROOT, "build", "gen")
GEN = DEFAULT_GEN_DIR
FUNCTIONS_JSON = os.path.join(GEN, "functions.json")
CALLGRAPH_JSON = os.path.join(ROOT, "build", "analysis", "callgraph.json")
RAMCODE = os.path.join(GEN, "ramcode_ff9000.bin")
RAMCODE_BASE = 0xFF9000
TABLE = os.path.join(GEN, "liveness.txt")
REPORT = os.path.join(GEN, "liveness_report.txt")
TABLE_PAIRS = os.path.join(GEN, "liveness_table_pairs.txt")


def configure_gen_dir(path):
    global GEN, FUNCTIONS_JSON, RAMCODE, TABLE, REPORT, TABLE_PAIRS
    GEN = os.path.abspath(path)
    FUNCTIONS_JSON = os.path.join(GEN, "functions.json")
    RAMCODE = os.path.join(GEN, "ramcode_ff9000.bin")
    TABLE = os.path.join(GEN, "liveness.txt")
    REPORT = os.path.join(GEN, "liveness_report.txt")
    TABLE_PAIRS = os.path.join(GEN, "liveness_table_pairs.txt")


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


def d_mask(bits, register):
    """The 32-bit value mask of a data register's live byte groups."""
    groups = (bits >> (3 * register)) & 7
    value = 0
    for byte_mask, index in GROUP_BYTES:
        if groups & (1 << index):
            value |= byte_mask
    return value


def format_bits(bits):
    if bits & ALL == ALL:
        return "all"
    parts = []
    for register in range(8):
        mask = d_mask(bits, register)
        if mask == 0xFFFFFFFF:
            parts.append("d%d" % register)
        elif mask:
            parts.append("d%d:%08X" % (register, mask))
    for register in range(8):
        if bits & a_bit(register):
            parts.append("a%d" % register)
    flags = "".join(letter for i, letter in enumerate(FLAG_NAMES)
                    if bits & (1 << (32 + i)))
    if flags:
        parts.append(flags)
    return ",".join(parts) if parts else "none"


def parse_bits(text):
    if text == "all":
        return ALL
    bits = 0
    if text == "none":
        return bits
    for part in text.split(","):
        if part[0] == "d":
            register = int(part[1])
            mask = int(part[3:], 16) if ":" in part else 0xFFFFFFFF
            bits |= d_bits(register, groups_of(mask))
        elif part[0] == "a":
            bits |= a_bit(int(part[1]))
        else:
            for letter in part:
                bits |= 1 << (32 + FLAG_NAMES.index(letter))
    return bits


class LivenessError(Exception):
    pass


class TableControlError(Exception):
    pass


# ---------------------------------------------------------------- C effects

LABEL_RE = re.compile(r"\n\s*L_([0-9A-F]{6}): INSN\(0x[0-9A-F]+, \d+\) \{")
BODY_RE = re.compile(r"(?m)^void (fn|orig)_([0-9A-F]{6})\(struct cpu \*c\)\n\{")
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
    """Bits a read occurrence uses, narrowed by a mask or a narrowing cast."""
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
    """(statement, brace depth) in order; braces separate statements."""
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
    """Ordered use/kill events of one stretch of translated C."""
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
    """address -> translated C of that instruction's block."""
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
    """Blank comments, strings and preprocessor lines without moving offsets."""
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
    """address -> every translated copy (path, line, text), in file order."""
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


def copy_conflict_line(conflicts):
    if not conflicts:
        return None
    detail = ",".join("%06X:%s" % (addr, "+".join(fields))
                      for addr, fields, _count in conflicts[:10])
    return "FAIL: liveness block_copies_disagree=%d addresses=%s" % (
        len(conflicts), detail)


def scan_source_unknowns():
    """Unknown call names at every place in every block copy and function body."""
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
    """True when every exit leaves A7 where the entry found it and no store
    reaches the return slot; anything else (dropped return addresses,
    computed returns, A7 rewrites) makes the analysis give up on it."""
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
    """A7 displacement of one instruction, None when it is not a plain push,
    pop or constant adjustment (or when it writes at or above the return
    address)."""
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


def read_callgraph():
    with open(CALLGRAPH_JSON, "r", encoding="utf-8") as handle:
        return json.load(handle)


def collect_unknown_blocks(functions, blocks):
    unknown_blocks = []
    for function in functions:
        if function.record["ram"]:
            continue
        for addr in function.addresses:
            block = blocks.get(addr)
            if block is None:
                raise LivenessError("no translated block for %06X" % addr)
            text = call_prefix(block) if addr in function.calls else block
            effects = c_effects(text)
            if effects.unknown:
                unknown_blocks.append((addr, effects.unknown))
    return unknown_blocks


def scan_unknown_blocks():
    return scan_source_unknowns()


def unknown_call_line(unknown_blocks):
    names = []
    occurrences = 0
    for _addr, block_names in unknown_blocks:
        occurrences += len(block_names)
        names.extend(block_names)
    distinct = sorted(set(names))
    if not distinct:
        return None
    return "FAIL: liveness unknown_calls=%d occurrences=%d names=%s" % (
        len(distinct), occurrences, ",".join(distinct[:10]))


def word_values(data, base):
    """32-bit big-endian values at every even offset -> offsets."""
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
        self.callgraph = read_callgraph()
        self.blocks = load_blocks()
        self.owners = defaultdict(list)
        for function in self.functions.values():
            for addr in function.addresses:
                self.owners[addr].append(function.entry)
        self.site_targets = defaultdict(set)
        self.site_open = set()
        self.observed_targets = set()
        self.table_targets = set()
        for edge in self.callgraph["edges"]:
            kind = edge["kind"]
            if kind in ("call-table", "jump-table"):
                for site in edge["sites"]:
                    self.site_targets[site].add(edge["to"])
                self.table_targets.add(edge["to"])
            elif kind in ("call-indirect", "jump-indirect"):
                for site in edge["sites"]:
                    self.site_open.add(site)
                self.observed_targets.add(edge["to"])
        self.insns = {}
        self._indirect_db()
        self.recovered_targets = {site: set(targets)
                                  for site, targets in self.site_targets.items()}
        self.table_reach = self._table_reach()
        if widen_tables:
            for site, reach in self.table_reach.items():
                self.site_targets[site] |= reach
        self._address_taken()
        self._effects()
        self._intrinsic()

    def _indirect_db(self):
        path = os.path.join(ROOT, "db", "indirect.txt")
        with open(path, "r", encoding="utf-8") as handle:
            for line in handle:
                fields = line.split()
                if len(fields) >= 3 and fields[0] in ("c", "j"):
                    site, target = int(fields[1], 16), int(fields[2], 16)
                    if target not in self.site_targets.get(site, ()):
                        self.observed_targets.add(target)
                        self.site_open.add(site)

    # ------------------------------------------------------------ table bounds

    def _straight_before(self, function, addr, count):
        """Up to `count` instructions that run, in order, right before
        `addr` with no other way in (review 0012 S6: a join could bring an
        index that skipped the mask)."""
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
        """The byte offsets a d<xreg>.w index can hold at `addr`, from an
        andi mask and the doublings and shifts after it; None when the code
        proves no bound."""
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
        """Review 0012 S6: m68k_jump dispatches to any translated entry, so
        an index past a recovered table lands on a neighbour's entry. Where
        an andi mask bounds the index, every entry the mask allows gets this
        site's context (site -> extra entries). Where nothing bounds it, the
        site is listed in self.table_assumed: those rest on assumption A2,
        which the check build traps on (liveness_table_check)."""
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
        """jmp/jsr (aN) after `lea table,aN` and a load through
        (0,aN,dM.w): a long pointer (movea.l) or a word offset added to the
        table base (adda.w, or move.w + adda.w). None when the form is not
        one of these or the added offset is not 16 bits."""
        before = self._straight_before(function, site, 4)
        insns = [self.insns.get(addr) or decode(self.rom, addr)
                 for addr in before]
        if len(insns) < 2:
            return None
        load = insns[0]
        index_reg = None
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
        """GEN (read before written, nothing live at exit) and KILL (written
        on every path to every exit) for every function, to a fixpoint."""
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
        """Backward liveness over the body; returns address -> live-in.
        sink(kind, target, live) receives each context this body gives a
        callee or tail/table target."""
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

    def solve(self):
        self.summaries()
        live_out = {}
        self.contexts = defaultdict(set)
        for entry, function in self.functions.items():
            live_out[entry] = ALL if function.reasons else A7
        live_out[POINTER] = A7
        changed = True
        passes = 0
        while changed:
            changed = False
            passes += 1
            for entry, function in self.functions.items():
                if function.pointer and not function.reasons:
                    merged = live_out[entry] | live_out[POINTER]
                    if merged != live_out[entry]:
                        live_out[entry] = merged
                        changed = True
            for entry, function in self.functions.items():
                if function.record["ram"]:
                    continue
                gathered = {}

                def sink(target, live, gathered=gathered):
                    gathered[target] = gathered.get(target, 0) | live

                self.live_in(function, live_out[entry], self.gen, self.kill,
                             sink)
                for target, live in gathered.items():
                    if target not in live_out:
                        continue
                    self.contexts[target].add(entry)
                    merged = live_out[target] | live | A7
                    if merged != live_out[target]:
                        live_out[target] = merged
                        changed = True
        self.live_out = live_out
        self.passes = passes
        return live_out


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
    """The kinds of address a register value may hold: a constant, or a set
    of 'memory', 'hardware' and 'unknown' (one per context it joins)."""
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
    """An address register moved by delta; RAM pointers (FFxxxx) and ROM
    stay outside the hardware window under a 16-bit displacement."""
    if isinstance(value, int):
        return (value + delta) & 0xFFFFFFFF
    if value is None:
        return value
    if not small and SAFE in value:
        return (value - {SAFE}) | {UNKNOWN}
    return value


def address_transfer(insn, state):
    """New address-register values after one instruction (a7 stays SAFE)."""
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
    """'memory', 'hardware' or 'unknown' for the data accesses of one
    instruction, and the reason."""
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
    """Per function: (verdict, [(pc, kind, why)]) where verdict is 'memory',
    'hardware' or 'unknown'; entry values of a0-a6 come from every caller."""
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

def eligible_leaves(program):
    """The verifier's eligible leaves: the one list collect_eligible gives."""
    import verify_leaf
    saved = verify_leaf.FUNCTIONS_JSON
    verify_leaf.FUNCTIONS_JSON = FUNCTIONS_JSON
    try:
        return verify_leaf.eligible_entries(program.rom)
    finally:
        verify_leaf.FUNCTIONS_JSON = saved


def eligible_comparison(program):
    leaves = eligible_leaves(program)
    import verify_leaf
    saved = verify_leaf.FUNCTIONS_JSON
    verify_leaf.FUNCTIONS_JSON = FUNCTIONS_JSON
    try:
        verifier = verify_leaf.eligible_entries(program.rom)
    finally:
        verify_leaf.FUNCTIONS_JSON = saved
    if leaves != verifier:
        missing = sorted(set(verifier) - set(leaves))
        extra = sorted(set(leaves) - set(verifier))
        return ("FAIL: liveness eligible_leaves differs from verify-leaf: "
                "liveness=%d verify=%d missing=%s extra=%s"
                % (len(leaves), len(verifier),
                   ",".join("%06X" % entry for entry in missing) or "-",
                   ",".join("%06X" % entry for entry in extra) or "-"))
    return ("PASS: liveness eligible_leaves same as verify-leaf: %d functions"
            % len(verifier))


def hardware_text(verdict, sites):
    if not sites:
        return "hw=no"
    listed = ",".join("%06X" % addr for addr, _kind, _why in sites[:8])
    deciding = next((why for _addr, kind, why in sites if kind == verdict),
                    sites[0][2])
    return "hw=%s:%s(%s)" % ("yes" if verdict == HARDWARE else "unknown",
                             listed, deciding.replace(" ", "_"))


def table_lines(program):
    lines = []
    hardware = program.hardware
    for entry in sorted(program.functions):
        function = program.functions[entry]
        live = program.live_out[entry]
        if function.reasons:
            reason = "conservative: " + "; ".join(function.reasons)
        elif function.pointer:
            reason = ("pointer target (%s): every open indirect site's "
                      "context" % function.pointer)
        else:
            reason = "callers known"
        if not function.reasons and live & ALL == ALL:
            reason += "; all live from contexts"
        lines.append("%06X live=%s written=%s %s reason=%s" % (
            entry, format_bits(live), format_bits(function.may_write),
            hardware_text(*hardware[entry]), reason))
    return lines


def count_bits(bits):
    return bin(bits).count("1")


def register_units(bits):
    units = set()
    for register in range(8):
        if (bits >> (3 * register)) & 7:
            units.add("d%d" % register)
        if bits & a_bit(register):
            units.add("a%d" % register)
    return units


def statistics(program, leaves):
    flags_written = flags_live = 0
    regs_written = regs_live = 0
    groups_written = groups_live = 0
    no_live_flag = no_live_output = conservative = 0
    for entry in leaves:
        function = program.functions[entry]
        written = function.may_write & ~A7
        live = program.live_out[entry]
        if function.reasons or function.pointer or live & ALL == ALL:
            conservative += 1
        flags = written & FLAGS
        flags_written += count_bits(flags)
        flags_live += count_bits(flags & live)
        units = register_units(written & REGISTERS)
        regs_written += len(units)
        regs_live += len(units & register_units(written & live & REGISTERS))
        groups_written += count_bits(written & REGISTERS)
        groups_live += count_bits(written & live & REGISTERS)
        if not flags & live:
            no_live_flag += 1
        if not written & live:
            no_live_output += 1
    return {
        "leaves": len(leaves), "conservative": conservative,
        "flags_written": flags_written, "flags_live": flags_live,
        "regs_written": regs_written, "regs_live": regs_live,
        "groups_written": groups_written, "groups_live": groups_live,
        "no_live_flag": no_live_flag, "no_live_output": no_live_output,
    }


def percent(part, whole):
    return 100.0 * part / whole if whole else 0.0


def flag_readers(program, limit=12):
    """Call sites whose code after the return reads a condition code the
    callee left (the callee returns a result in a flag)."""
    found = []
    for entry in sorted(program.functions):
        function = program.functions[entry]
        for site, call in sorted(function.calls.items()):
            target = call["target"]
            if target == "indirect" or call["return"] not in function.effects:
                continue
            effects = function.effects[call["return"]]
            first = effects.events[0] if effects.events else None
            if first and first[0] == "use" and first[1] & FLAGS and \
                    first[1] != ALL and not first[1] & ~FLAGS & ~A7:
                found.append((entry, site, target, first[1] & FLAGS))
    return found


def report_lines(program, leaves, stats):
    lines = []
    reasons = defaultdict(int)
    for function in program.functions.values():
        for reason in function.reasons:
            reasons[re.sub(r" at [0-9A-F]{6}$", "", reason)] += 1
    total = len(program.functions)
    all_live = sum(1 for entry in program.functions
                   if program.live_out[entry] & ALL == ALL)
    lines.append("functions=%d all_live=%d passes=%d unknown_c_blocks=%d"
                 % (total, all_live, program.passes,
                    len(program.unknown_blocks)))
    pointers = sum(1 for function in program.functions.values()
                   if function.pointer and not function.reasons)
    lines.append("pointer targets=%d share the context of every open indirect "
                 "site: %s" % (pointers,
                               format_bits(program.live_out[POINTER])))
    for reason, count in sorted(reasons.items(), key=lambda kv: -kv[1]):
        lines.append("conservative reason: %-45s functions=%d"
                     % (reason, count))
    lines.append("eligible leaves=%d conservative_or_all_live=%d"
                 % (stats["leaves"], stats["conservative"]))
    lines.append("flag bits written=%d live=%d dead=%d dead_share=%.1f%%"
                 % (stats["flags_written"], stats["flags_live"],
                    stats["flags_written"] - stats["flags_live"],
                    percent(stats["flags_written"] - stats["flags_live"],
                            stats["flags_written"])))
    lines.append("registers written=%d live=%d dead=%d dead_share=%.1f%%"
                 % (stats["regs_written"], stats["regs_live"],
                    stats["regs_written"] - stats["regs_live"],
                    percent(stats["regs_written"] - stats["regs_live"],
                            stats["regs_written"])))
    lines.append("register byte groups written=%d live=%d dead_share=%.1f%%"
                 % (stats["groups_written"], stats["groups_live"],
                    percent(stats["groups_written"] - stats["groups_live"],
                            stats["groups_written"])))
    lines.append("leaves with no live flag=%d (%.1f%%) no live output=%d "
                 "(%.1f%%)" % (stats["no_live_flag"],
                               percent(stats["no_live_flag"], stats["leaves"]),
                               stats["no_live_output"],
                               percent(stats["no_live_output"],
                                       stats["leaves"])))
    verdicts = defaultdict(int)
    for entry in leaves:
        verdicts[program.hardware[entry][0]] += 1
    lines.append("eligible leaves by data accesses: memory=%d hardware=%d "
                 "unknown=%d" % (verdicts[SAFE], verdicts[HARDWARE],
                                 verdicts[UNKNOWN]))
    readers = flag_readers(program)
    lines.append("call sites whose return reads only a flag the callee left: "
                 "%d" % len(readers))
    for entry, site, target, flags in readers[:12]:
        lines.append("  %06X calls %06X at %06X, reads %s right after"
                     % (entry, target, site, format_bits(flags)))
    for addr, names in program.unknown_blocks[:20]:
        lines.append("unknown call in block %06X: %s" % (addr, ",".join(names)))
    lines.append("per eligible leaf: ADDR live-out | written | dead")
    for entry in leaves:
        function = program.functions[entry]
        written = function.may_write & ~A7
        live = program.live_out[entry]
        lines.append("  %06X live=%s written=%s dead=%s%s" % (
            entry, format_bits(live), format_bits(written),
            format_bits(written & ~live),
            "" if not function.reasons else " (conservative)"))
    return lines


def load_rom():
    with open(ROM, "rb") as handle:
        return handle.read()


def write_atomic(path, lines):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    temporary = path + ".tmp"
    with open(temporary, "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines) + "\n")
    os.replace(temporary, path)


def table_pairs(program):
    """Every (site, target) a recovered table site may jump to under this
    analysis: the recovered and mask-bounded targets, plus the targets
    observed at it (db/indirect.txt)."""
    pairs = set()
    for site, targets in program.site_targets.items():
        if site in program.recovered_targets:
            pairs.update((site, target) for target in targets)
    with open(os.path.join(ROOT, "db", "indirect.txt"), "r",
              encoding="utf-8") as handle:
        for line in handle:
            fields = line.split()
            if len(fields) >= 3 and fields[0] in ("c", "j"):
                site = int(fields[1], 16)
                if site in program.recovered_targets:
                    pairs.add((site, int(fields[2], 16)))
    return sorted(pairs)


def table_bound_violations(program, live_out):
    """Entries a mask-bounded index reaches beyond the recovered table whose
    live-out lacks what the jumper or the call's return reads."""
    found = []
    widened = {site: program.recovered_targets[site] | extra
               for site, extra in program.table_reach.items()}
    saved = program.site_targets
    program.site_targets = defaultdict(set, saved)
    program.site_targets.update(widened)
    try:
        for entry, function in program.functions.items():
            if function.record["ram"]:
                continue

            def sink(target, live, entry=entry):
                missing = live & ~live_out.get(target, ALL) & ~A7
                if missing and target in live_out:
                    found.append((entry, target, missing))

            program.live_in(function, live_out[entry], program.gen,
                            program.kill, sink)
    finally:
        program.site_targets = saved
    return found


def table_bounds(args):
    """Negative control for review 0012 S6: the table computed as before
    (recovered targets only) must break the mask bound somewhere, 0162E8
    -> 0163CC among them; the current table must not."""
    rom = load_rom()
    trusted = Program(rom, widen_tables=False)
    unknown_line = unknown_call_line(trusted.unknown_blocks)
    if unknown_line:
        print(unknown_line)
        return 1
    conflict_line = copy_conflict_line(trusted.copy_conflicts)
    if conflict_line:
        print(conflict_line)
        return 1
    trusted.table_reach = Program(rom).table_reach
    trusted.solve()
    control = table_bound_violations(trusted, trusted.live_out)
    sound = Program(rom)
    sound.solve()
    current = table_bound_violations(sound, sound.live_out)
    for entry, target, missing in control[:8]:
        print("control: %06X reaches %06X past its table; missing %s"
              % (entry, target, format_bits(missing)))
    reviewer = any(target == 0x0163CC for _entry, target, _m in control)
    print("widened sites=%d extra entries=%d assumed (A2, trapped in the "
          "check build)=%d" % (len(sound.table_reach),
                               sum(len(v) for v in sound.table_reach.values()),
                               len(sound.table_assumed)))
    if not control or not reviewer or current:
        print("FAIL: liveness table-bounds control_violations=%d "
              "0163CC_caught=%s current_violations=%d"
              % (len(control), reviewer, len(current)))
        return 1
    print("PASS: liveness table-bounds control_violations=%d "
          "current_violations=0" % len(control))
    return 0


def build(args, program=None):
    if program is None:
        program = Program(load_rom())
    program.solve()
    program.hardware = hardware_analysis(program)
    leaves = eligible_leaves(program)
    stats = statistics(program, leaves)
    report = report_lines(program, leaves, stats)
    for line in report[:16]:
        print(line)
    unknown_line = unknown_call_line(program.unknown_blocks)
    if unknown_line:
        print(unknown_line)
        return 1
    conflict_line = copy_conflict_line(program.copy_conflicts)
    if conflict_line:
        print(conflict_line)
        return 1
    header = ["# liveness at exit: ADDR live=<registers and flags read after "
              "the return> written=<may be written by the body> reason=",
              "# generated by tools/liveness.py from build/gen and "
              "build/analysis/callgraph.json; never committed"]
    write_atomic(args.out, header + table_lines(program))
    write_atomic(TABLE_PAIRS, ["%06X %06X" % pair
                               for pair in table_pairs(program)])
    write_atomic(args.report, report)
    dead = stats["flags_written"] - stats["flags_live"]
    print("PASS: liveness functions=%d dead_flag_bits=%.1f%%"
          % (len(program.functions), percent(dead, stats["flags_written"])))
    return 0


def read_table(path=None):
    if path is None:
        path = TABLE
    table = {}
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            if line.startswith("#") or not line.strip():
                continue
            fields = line.split(" ", 4)
            entry = int(fields[0], 16)
            live = parse_bits(fields[1][len("live="):])
            written = parse_bits(fields[2][len("written="):])
            table[entry] = (live, written, fields[4].strip()[len("reason="):],
                            fields[3][len("hw="):])
    return table


def show(args):
    table = read_table(args.table)
    for text in args.addresses:
        entry = int(text, 16)
        if entry not in table:
            print("%06X: not a function" % entry)
            continue
        live, written, reason, hardware = table[entry]
        print("%06X live=%s written=%s dead=%s hw=%s reason=%s" % (
            entry, format_bits(live), format_bits(written),
            format_bits(written & ~live & ~A7), hardware, reason))
    return 0


def self_test(args):
    failures = []

    def expect(name, got, want):
        if got != want:
            failures.append("%s: got %s want %s" % (name, format_bits(got),
                                                    format_bits(want)))
        else:
            print("ok %s" % name)

    merge = c_effects("uint32_t src0 = (c->d[1] & 0x000000FFu);\n"
                      "c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((src0) & 0xFFu);")
    expect("byte merge reads only the source byte",
           merge.backward(d_bits(0)), d_bits(0, 6) | d_bits(1, 1))
    expect("byte merge writes only the low byte", merge.may_write, d_bits(0, 1))
    flags = c_effects("c->x = c->c = (uint8_t)(c->d[2] != 0);\n"
                      "c->n = 0;\nc->z = 1;\nc->v = 0;")
    expect("chained flag assignment kills X and C",
           flags.backward(FLAGS), d_bits(2))
    branch = c_effects("c->pending += ((c->z) ? 0 : -2) * 7;\n"
                       "if (c->z) goto L_000010;")
    expect("branch reads Z", branch.backward(0), Z_BIT)
    conditional = c_effects("uint32_t count0 = (uint16_t)(c->d[7] - 1u);\n"
                            "if (!(0)) {\n"
                            "  c->d[7] = (c->d[7] & 0xFFFF0000u) | count0;\n}\n")
    expect("a write inside a branch does not kill",
           conditional.backward(d_bits(7, 3)), d_bits(7))
    rts = c_effects("uint32_t ret0 = rd32(c->a[7]);\nc->a[7] += 4;\n"
                    "c->pc = (ret0);\nreturn;")
    expect("rts reads A7", rts.backward(0), A7)
    sr = c_effects("uint32_t sr0 = m68k_get_sr(c);")
    expect("get_sr reads every flag", sr.backward(0), FLAGS)
    unknown = c_effects("mystery(c);")
    expect("an unknown call makes everything live", unknown.backward(0), ALL)
    cast = c_effects("wr16((base0 - 2u), (uint16_t)(c->d[3]));")
    expect("a narrowing cast reads the low word", cast.backward(0),
           d_bits(3, 3))
    expect("format/parse round trip",
           parse_bits(format_bits(d_bits(0, 1) | a_bit(1) | Z_BIT)),
           d_bits(0, 1) | a_bit(1) | Z_BIT)
    if failures:
        for line in failures:
            print("FAIL " + line)
        print("FAIL: liveness self-test %d failures" % len(failures))
        return 1
    print("PASS: liveness self-test")
    return 0


# ---------------------------------------------------------------- poisoning

POISON_ROOT = os.path.join(ROOT, "build", "liveness")
RTS_RE = re.compile(r"(c->a\[7\] \+= 4;\n\s*c->pc = \(ret\d+\);\n)(\s*)return;")
MOVIE_FRAMES = (("attract", 9000), ("idle", 3000), ("level1", 3600),
                ("options", 3400), ("pause", 3200), ("random", 6000),
                ("round1_long", 14000), ("sound_test", 1740))
PILOT = (0x004D10, 0x00661E, 0x0053FC, 0x006474, 0x01045A, 0x006A7E,
         0x041F34, 0x008F32, 0x00460A, 0x004A6C)
STACK_WINDOW = (0xFC20, 0xFE00)
STATE_EVERY = 50
HASH_COLUMNS = ("fb", "ram", "vram", "cram", "vsram", "regs")


def read_table_pairs(path=None):
    if path is None:
        path = TABLE_PAIRS
    pairs = []
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            fields = line.split()
            if len(fields) == 2:
                pairs.append((int(fields[0], 16), int(fields[1], 16)))
    return pairs


def poison_sources(table, out, pairs):
    """A private copy of build/gen whose every RTS overwrites the dead
    registers and flags of its function, and whose every recovered table
    jump traps on a target outside the pairs the analysis assumed
    (assumption A2, review 0012 S6). Test-only; never linked into the
    game."""
    os.makedirs(out, exist_ok=True)
    patched = 0
    sites = sorted({site for site, _target in pairs})
    site_re = re.compile(r"(\n(\s*)c->jump_from = 0x0*(%s)u;)" % "|".join(
        "%X" % site for site in sites)) if sites else None
    for path in sorted(glob.glob(os.path.join(GEN, "gen_*.c"))):
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
        if re.match(r"gen_\d+\.c$", os.path.basename(path)):
            pieces = BODY_RE.split(text)
            rebuilt = [pieces[0]]
            for index in range(1, len(pieces), 3):
                owner = int(pieces[index + 1], 16)
                body = pieces[index + 2]
                if owner in table:
                    body, count = RTS_RE.subn(
                        r"\1\2liveness_poison(c, 0x%06Xu);\n\2return;" % owner,
                        body)
                    patched += count
                rebuilt.append("void %s_%s(struct cpu *c)\n{"
                               % (pieces[index], pieces[index + 1]))
                rebuilt.append(body)
            text = "".join(rebuilt)
            if site_re is not None:
                text = site_re.sub(
                    lambda m: "\n%sliveness_table_check(c, 0x%06Xu);%s" % (
                        m.group(2), int(m.group(3), 16), m.group(1)), text)
        with open(os.path.join(out, os.path.basename(path)), "w",
                  encoding="utf-8") as handle:
            handle.write(text)
    with open(os.path.join(GEN, "gen.h"), "r", encoding="utf-8") as handle:
        header = handle.read()
    header += ("\nvoid liveness_poison(struct cpu *c, uint32_t owner);\n"
               "void liveness_table_check(struct cpu *c, uint32_t site);\n")
    with open(os.path.join(out, "gen.h"), "w", encoding="utf-8") as handle:
        handle.write(header)
    rows = []
    for entry in sorted(table):
        live = table[entry][0] | A7
        dead_d = ["0x%08Xu" % (~d_mask(live, register) & 0xFFFFFFFF)
                  for register in range(8)]
        dead_a = sum(1 << register for register in range(8)
                     if not live & a_bit(register))
        dead_flags = sum(1 << index for index in range(5)
                         if not live & (1 << (32 + index)))
        rows.append("  { 0x%06Xu, { %s }, 0x%02Xu, 0x%02Xu }," % (
            entry, ", ".join(dead_d), dead_a, dead_flags))
    runtime = POISON_RUNTIME % {
        "count": len(rows), "rows": "\n".join(rows),
        "pair_count": max(len(pairs), 1),
        "pairs": "\n".join("  0x%012Xull," % ((site << 24) | target)
                           for site, target in pairs) or "  0,"}
    with open(os.path.join(out, "liveness_poison.c"), "w",
              encoding="utf-8") as handle:
        handle.write(runtime)
    return patched


POISON_RUNTIME = r"""/* generated by tools/liveness.py poison: test-only */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "m68k.h"

struct poison_row { uint32_t owner; uint32_t dead_d[8]; uint8_t dead_a, dead_flags; };
static const struct poison_row rows[%(count)d] = {
%(rows)s
};
static uint8_t enabled[%(count)d];
static unsigned long long hits[%(count)d];
static uint64_t state = 0x9E3779B97F4A7C15ull;
static int ready;

static uint64_t next_random(void)
{
  state += 0x9E3779B97F4A7C15ull;
  uint64_t z = state;
  z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ull;
  z = (z ^ (z >> 27)) * 0x94D049BB133111EBull;
  return z ^ (z >> 31);
}

static int find(uint32_t owner)
{
  int low = 0, high = %(count)d - 1;
  while (low <= high) {
    int middle = (low + high) / 2;
    if (rows[middle].owner == owner) return middle;
    if (rows[middle].owner < owner) low = middle + 1;
    else high = middle - 1;
  }
  return -1;
}

static void write_hits(void)
{
  const char *path = getenv("LIVENESS_POISON_HITS");
  if (!path) return;
  FILE *f = fopen(path, "w");
  if (!f) return;
  for (int i = 0; i < %(count)d; i++)
    if (hits[i]) fprintf(f, "%%06X %%llu\n", (unsigned)rows[i].owner, hits[i]);
  fclose(f);
}

static void setup(void)
{
  ready = 1;
  const char *seed = getenv("LIVENESS_POISON_SEED");
  if (seed) state ^= strtoull(seed, NULL, 0);
  const char *path = getenv("LIVENESS_POISON_SET");
  if (!path) return;
  FILE *f = fopen(path, "r");
  if (!f) { fprintf(stderr, "liveness_poison: cannot read %%s\n", path); exit(3); }
  char line[64];
  while (fgets(line, sizeof line, f)) {
    int index = find((uint32_t)strtoul(line, NULL, 16));
    if (index >= 0) enabled[index] = 1;
  }
  fclose(f);
  atexit(write_hits);
}

static const uint64_t pairs[%(pair_count)d] = {
%(pairs)s
};

static unsigned long long pair_hits[%(pair_count)d];
static int pair_hits_armed;

static void write_pair_hits(void)
{
  FILE *f = fopen(getenv("LIVENESS_TABLE_HITS"), "w");
  if (!f) return;
  for (int i = 0; i < %(pair_count)d; i++)
    if (pair_hits[i])
      fprintf(f, "%%012llX %%llu\n", (unsigned long long)pairs[i], pair_hits[i]);
  fclose(f);
}

void liveness_table_check(struct cpu *c, uint32_t site)
{
  uint64_t key = ((uint64_t)site << 24) | (c->pc & 0xFFFFFFu);
  const char *drop = getenv("LIVENESS_TABLE_DROP");
  if (!pair_hits_armed) {
    pair_hits_armed = 1;
    if (getenv("LIVENESS_TABLE_HITS")) atexit(write_pair_hits);
  }
  int low = 0, high = %(pair_count)d - 1;
  while (low <= high) {
    int middle = (low + high) / 2;
    if (pairs[middle] == key) {
      if (drop && strtoull(drop, NULL, 16) == key) break;
      pair_hits[middle]++;
      return;
    }
    if (pairs[middle] < key) low = middle + 1;
    else high = middle - 1;
  }
  fprintf(stderr, "LIVENESS TABLE BOUND: site %%06X jumps to %%06X, outside "
          "the targets the liveness table assumed\n", (unsigned)site,
          (unsigned)(c->pc & 0xFFFFFFu));
  exit(5);
}

void liveness_poison(struct cpu *c, uint32_t owner)
{
  if (!ready) setup();
  int index = find(owner);
  if (index < 0 || !enabled[index]) return;
  const struct poison_row *row = &rows[index];
  hits[index]++;
  uint64_t r = next_random();
  for (int i = 0; i < 8; i++) {
    if (row->dead_d[i])
      c->d[i] = (c->d[i] & ~row->dead_d[i]) | ((uint32_t)next_random() & row->dead_d[i]);
    if (row->dead_a & (1u << i)) c->a[i] = (uint32_t)next_random();
  }
  if (row->dead_flags & 1u) c->x = (uint8_t)(r & 1);
  if (row->dead_flags & 2u) c->n = (uint8_t)((r >> 1) & 1);
  if (row->dead_flags & 4u) c->z = (uint8_t)((r >> 2) & 1);
  if (row->dead_flags & 8u) c->v = (uint8_t)((r >> 3) & 1);
  if (row->dead_flags & 16u) c->c = (uint8_t)((r >> 4) & 1);
}
"""


def run_parallel(commands, jobs=4):
    import concurrent.futures
    import subprocess

    def one(command):
        return subprocess.run(command, cwd=ROOT, capture_output=True,
                              text=True)

    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        results = list(pool.map(one, commands))
    for command, result in zip(commands, results):
        if result.returncode != 0:
            raise LivenessError("%s failed: %s" % (
                " ".join(command[:3]), (result.stdout + result.stderr)[-800:]))


def poison_build(table, link, cflags, digest):
    """Compile the poisoned copy once per table digest; returns the binary."""
    source = os.path.join(POISON_ROOT, "gen")
    objects = os.path.join(POISON_ROOT, "obj")
    binary = os.path.join(POISON_ROOT, "ristar-headless-poison")
    stamp = os.path.join(POISON_ROOT, "stamp")
    try:
        with open(stamp, "r", encoding="utf-8") as handle:
            if handle.read().strip() == digest and os.path.exists(binary):
                return binary, None
    except OSError:
        pass
    patched = poison_sources(table, source, read_table_pairs())
    os.makedirs(objects, exist_ok=True)
    commands = []
    outputs = []
    for path in sorted(glob.glob(os.path.join(source, "*.c"))):
        output = os.path.join(objects, os.path.basename(path)[:-2] + ".o")
        outputs.append(output)
        commands.append(["clang"] + cflags.split() + ["-I" + source,
                                                      "-c", path, "-o", output])
    run_parallel(commands)
    run_parallel([["clang", "-g"] + outputs + link.split()
                  + ["-lm", "-o", binary]], 1)
    with open(stamp, "w", encoding="utf-8") as handle:
        handle.write(digest + "\n")
    return binary, patched


def run_movies(binary, label, movies, set_path, seed, jobs=3):
    import subprocess
    root = os.path.join(POISON_ROOT, "runs", label)
    os.makedirs(root, exist_ok=True)
    commands = []
    for movie, frames in movies:
        out = os.path.join(root, movie)
        if os.path.isdir(out):
            import shutil
            shutil.rmtree(out)
        commands.append((movie, out, [
            binary, "--rom", ROM, "--movie",
            os.path.join(ROOT, "movies", movie + ".txt"), "--out", out,
            "--frames", str(frames), "--frame-every", "100000000",
            "--state-every", str(STATE_EVERY)]))
    import concurrent.futures

    def one(item):
        movie, out, command = item
        env = dict(os.environ)
        env.pop("LIVENESS_POISON_SET", None)
        env["LIVENESS_TABLE_HITS"] = out + ".pairs"
        if set_path:
            env["LIVENESS_POISON_SET"] = set_path
            env["LIVENESS_POISON_SEED"] = str(seed)
            env["LIVENESS_POISON_HITS"] = out + ".hits"
        result = subprocess.run(command, cwd=ROOT, capture_output=True,
                                text=True, env=env)
        with open(out + ".log", "w", encoding="utf-8") as handle:
            handle.write(result.stdout + result.stderr)
        return movie, out, result.returncode

    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        return list(pool.map(one, commands))


def read_hashes(path):
    rows = {}
    with open(path, "r", encoding="utf-8") as handle:
        for line in handle:
            fields = line.split()
            if len(fields) == 7 and fields[0].isdigit():
                rows[int(fields[0])] = fields[1:]
    return rows


def compare_movie(base, test):
    """First difference that is not dead stack: (frame, what) or None."""
    left = read_hashes(os.path.join(base, "hashes.txt"))
    right = read_hashes(os.path.join(test, "hashes.txt"))
    if len(left) != len(right):
        return (min(len(left), len(right)), "frame count %d vs %d"
                % (len(left), len(right)))
    for frame in sorted(left):
        for index, name in enumerate(HASH_COLUMNS):
            if name != "ram" and left[frame][index] != right[frame][index]:
                return frame, name
    for path in sorted(glob.glob(os.path.join(base, "state", "*.bin"))):
        other = os.path.join(test, "state", os.path.basename(path))
        with open(path, "rb") as handle:
            a = handle.read(0x10000)
        with open(other, "rb") as handle:
            b = handle.read(0x10000)
        for offset in range(0x10000):
            if a[offset] != b[offset] and not (
                    STACK_WINDOW[0] <= offset < STACK_WINDOW[1]):
                return (int(os.path.basename(path)[:-4]),
                        "ram FF%04X" % offset)
    return None


def choose_table_control_pair(counts, assumed):
    best = None
    for (site, target), count in counts.items():
        if site not in assumed:
            continue
        order = (-count, site, target)
        if best is None or order < best[0]:
            best = (order, (site, target, count))
    if best is None:
        raise TableControlError("no assumed-bound pair is executed")
    return best[1]


def table_trap_control(binary, movies, assumed):
    """The table-bound trap must fire on a pair the build really takes: the
    base run of the shortest movie records the (site, target) pairs it took;
    dropping the most frequent one whose site is assumed-bound must stop a
    rerun with exit 5 naming it."""
    import subprocess
    movie, frames = min(movies, key=lambda item: item[1])
    hits = os.path.join(POISON_ROOT, "runs", "base", movie + ".pairs")
    counts = {}
    with open(hits, "r", encoding="utf-8") as handle:
        for line in handle:
            fields = line.split()
            if len(fields) != 2:
                continue
            key = int(fields[0], 16)
            pair = (key >> 24, key & 0xFFFFFF)
            counts[pair] = counts.get(pair, 0) + int(fields[1])
    if not counts:
        raise LivenessError("table-bound control: %s took no recovered table "
                            "dispatch" % movie)
    base_log = os.path.join(POISON_ROOT, "runs", "base", movie + ".log")
    with open(base_log, "r", encoding="utf-8") as handle:
        if "LIVENESS TABLE BOUND" in handle.read():
            raise LivenessError("table-bound control: %s printed LIVENESS "
                                "TABLE BOUND with nothing dropped" % movie)
    try:
        site, target, count = choose_table_control_pair(counts, assumed)
    except TableControlError:
        raise TableControlError("no assumed-bound pair is executed by %s"
                                % movie)
    key = "%012X" % ((site << 24) | target)
    out = os.path.join(POISON_ROOT, "runs", "table-control")
    if os.path.isdir(out):
        import shutil
        shutil.rmtree(out)
    env = dict(os.environ, LIVENESS_TABLE_DROP=key)
    for name in ("LIVENESS_POISON_SET", "LIVENESS_TABLE_HITS"):
        env.pop(name, None)
    result = subprocess.run(
        [binary, "--rom", ROM, "--movie",
         os.path.join(ROOT, "movies", movie + ".txt"), "--out", out,
         "--frames", str(frames), "--frame-every", "100000000"],
        cwd=ROOT, capture_output=True, text=True, env=env)
    expected = "LIVENESS TABLE BOUND: site %06X jumps to %06X" % (site, target)
    trap = [line for line in (result.stdout + result.stderr).splitlines()
            if line.startswith(expected)]
    if result.returncode != 5 or not trap:
        tail = (result.stdout + result.stderr).strip().splitlines()[-2:]
        raise LivenessError("table-bound control: dropping %06X->%06X (taken "
                            "%d times by %s) gave exit %d and no trap: %s"
                            % (site, target, count, movie, result.returncode,
                               " | ".join(tail)))
    message = ("table-bound control: %d pairs taken by %s; dropping assumed "
               "pair %06X -> %06X (%d times): %s"
               % (len(counts), movie, site, target, count, trap[0]))
    return message, site, target


def poison_set(path, entries):
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("".join("%06X\n" % entry for entry in sorted(entries)))


def check(args):
    import hashlib
    import random
    import time
    started = time.monotonic()
    if args.table == TABLE or not os.path.exists(TABLE_PAIRS):
        program = Program(load_rom())
        status = build(argparse.Namespace(out=TABLE, report=REPORT), program)
        if status:
            return status
        assumed = set(program.table_assumed)
    else:
        unknown_line = unknown_call_line(scan_unknown_blocks())
        if unknown_line:
            print(unknown_line)
            return 1
        conflict_line = copy_conflict_line(scan_copy_conflicts())
        if conflict_line:
            print(conflict_line)
            return 1
        program = Program(load_rom())
        assumed = set(program.table_assumed)
    list_line = eligible_comparison(program)
    print(list_line)
    if list_line.startswith("FAIL:"):
        return 1
    table = read_table(args.table)
    hasher = hashlib.sha256()
    for path in (args.table, TABLE_PAIRS):
        with open(path, "rb") as handle:
            hasher.update(handle.read())
    digest = hasher.hexdigest()[:16]
    poisonable = sorted(entry for entry, row in table.items()
                        if (row[0] | A7) & ALL != ALL)
    if args.all:
        chosen = set(poisonable)
    else:
        chosen = set(random.Random(args.seed).sample(
            poisonable, min(args.sample, len(poisonable))))
        chosen |= {entry for entry in PILOT if entry in poisonable}
    names = args.movies.split(",") if args.movies != "all" else \
        [movie for movie, _frames in MOVIE_FRAMES]
    movies = [item for item in MOVIE_FRAMES if item[0] in names]
    binary, patched = poison_build(table, args.link, args.cflags, digest)
    built = time.monotonic()
    print("poisoned build: %s (%s RTS sites patched; table %s) %.0f s"
          % (os.path.relpath(binary, ROOT),
             "cached" if patched is None else patched, digest,
             built - started))
    set_path = os.path.join(POISON_ROOT, "set.txt")
    poison_set(set_path, chosen)
    base = run_movies(binary, "base", movies, None, args.seed)
    test = run_movies(binary, "poison", movies, set_path, args.seed)
    for movie, _out, code in base:
        if code != 0:
            with open(_out + ".log", "r", encoding="utf-8") as handle:
                tail = handle.read().strip().splitlines()[-3:]
            raise LivenessError("movie %s exited %d: %s"
                                % (movie, code, " | ".join(tail)))
    control_message, control_site, control_target = table_trap_control(
        binary, movies, assumed)
    print(control_message)
    executed = set()
    for movie, out, _code in test:
        try:
            with open(out + ".hits", "r", encoding="utf-8") as handle:
                executed.update(int(line.split()[0], 16) for line in handle)
        except OSError:
            pass
    failing = []
    for (movie, base_out, _a), (_m, test_out, code) in zip(base, test):
        difference = compare_movie(base_out, test_out)
        if code != 0:
            with open(test_out + ".log", "r", encoding="utf-8") as handle:
                tail = handle.read().strip().splitlines()[-1:]
            difference = (difference or (0, ""))[0], "exit %d %s" % (
                code, " ".join(tail))
        print("%-12s %s" % (movie, "identical outside the dead stack"
                            if difference is None else
                            "differs at frame %d (%s)" % difference))
        if difference is not None:
            failing.append((movie, dict(movies)[movie]))
    violations = []
    if failing:
        violations = bisect(binary, chosen & executed or chosen,
                            failing[:1], args.seed)
        for entry in violations:
            print("mask violation: %06X live=%s" % (
                entry, format_bits(table[entry][0])))
    print("poisoned=%d executed=%d movies=%d seed=%d wall=%.0f s"
          % (len(chosen), len(chosen & executed), len(movies), args.seed,
             time.monotonic() - started))
    pilot = sorted(entry for entry in PILOT if entry in chosen)
    print("pilot functions poisoned: %s" % (
        " ".join("%06X%s" % (entry, "" if entry in executed else "(not run)")
                 for entry in pilot) or "none (all live)"))
    if failing:
        print("FAIL: check-liveness mask_violations=%d %s"
              % (len(violations), ",".join("%06X" % entry
                                           for entry in violations)
                 or "unattributed"))
        return 1
    print("PASS: check-liveness mask_violations=0 poisoned=%d executed=%d"
          " unknown_calls=0 table_control=assumed site=%06X target=%06X"
          % (len(chosen), len(chosen & executed), control_site,
             control_target))
    return 0


def bisect(binary, suspects, failing, seed):
    """Halve the poisoned set on the first failing movie until single
    functions remain that change it on their own."""
    found = []
    work = [sorted(suspects)]
    round_index = 0
    while work and round_index < 64:
        group = work.pop()
        round_index += 1
        set_path = os.path.join(POISON_ROOT, "bisect.txt")
        poison_set(set_path, group)
        base = os.path.join(POISON_ROOT, "runs", "base", failing[0][0])
        result = run_movies(binary, "bisect", failing, set_path, seed, 1)
        difference = compare_movie(base, result[0][1])
        if result[0][2] != 0:
            difference = (0, "exit %d" % result[0][2])
        if difference is None:
            continue
        if len(group) == 1:
            found.append(group[0])
            continue
        middle = len(group) // 2
        work.append(group[middle:])
        work.append(group[:middle])
    return found


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)

    def add_gen_dir(subparser):
        subparser.add_argument("--gen-dir", default=DEFAULT_GEN_DIR)

    table = sub.add_parser("table")
    add_gen_dir(table)
    table.add_argument("--out", default=None)
    table.add_argument("--report", default=None)
    show_parser = sub.add_parser("show")
    show_parser.add_argument("addresses", nargs="+")
    add_gen_dir(show_parser)
    show_parser.add_argument("--table", default=None)
    sub.add_parser("self-test")
    table_bounds_parser = sub.add_parser("table-bounds")
    add_gen_dir(table_bounds_parser)
    check_parser = sub.add_parser("check")
    add_gen_dir(check_parser)
    check_parser.add_argument("--sample", type=int, default=240)
    check_parser.add_argument("--seed", type=int, default=20261210)
    check_parser.add_argument("--movies", default="idle,level1,options")
    check_parser.add_argument("--all", action="store_true")
    check_parser.add_argument("--table", default=None)
    check_parser.add_argument("--link", required=True)
    check_parser.add_argument("--cflags", required=True)
    args = parser.parse_args(argv)
    configure_gen_dir(getattr(args, "gen_dir", DEFAULT_GEN_DIR))
    for name, value in (("out", TABLE), ("report", REPORT), ("table", TABLE)):
        if hasattr(args, name) and getattr(args, name) is None:
            setattr(args, name, value)
    try:
        if args.command == "table":
            return build(args)
        if args.command == "show":
            return show(args)
        if args.command == "check":
            return check(args)
        if args.command == "table-bounds":
            return table_bounds(args)
        return self_test(args)
    except TableControlError as error:
        print("FAIL: check-liveness table control: %s" % error)
        return 1
    except LivenessError as error:
        print("FAIL: liveness %s" % error)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
