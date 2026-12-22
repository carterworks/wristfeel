#!/usr/bin/env python3
"""Check hand-written functions against the translated original on generated machine states."""
import argparse
import concurrent.futures
import functools
import hashlib
import json
import os
import random
import re
import secrets
import shutil
import struct
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

from instructions import CC_NAMES, decode

ROM = os.path.join(ROOT, "rom", "ristar.md")
DB = os.path.join(ROOT, "db")
GEN = os.path.join(ROOT, "build", "gen")
FUNCTIONS_JSON = os.path.join(GEN, "functions.json")
NAMES_DIR = os.path.join(ROOT, "build", "gen")
NAMES_DB = os.path.join(DB, "names")
NAMES_HEADER = os.path.join(NAMES_DIR, "names.h")
WORK_ROOT = os.path.join(ROOT, "build", "work", "verify_leaf")
HAND_DIR = os.path.join(ROOT, "src", "game", "hand")
REPLACEMENTS = os.path.join(ROOT, "src", "game", "replacements.txt")
PLATFORM = os.path.join(ROOT, "src", "platform")
GAME_MK = os.path.join(ROOT, "Makefile")
PLATFORM_HEADERS = ("m68k.h", "m68k_hand.h", "bus.h")
HEADER_DEPS = [os.path.join(PLATFORM, name) for name in PLATFORM_HEADERS]

DEFAULT_STATES = 20000
DEFAULT_DIRECTED_VARIANTS = 64
LUMP_LIMIT = 1120
CONSTANT_POOL_CAP = 64
POOL_CAP = 512

RAM_BASE = 0x00E00000
HARDWARE_START = 0xA00000
HARDWARE_END = 0xDFFFFF

READ_ONLY_DST_OPS = frozenset({
    "cmp", "cmpa", "cmpi", "cmpm", "tst", "btst", "lea", "pea", "jmp",
    "jsr",
})
FORBIDDEN_OPS = frozenset({"rte", "rtr", "trap", "stop", "reset", "illegal"})
ABSOLUTE_MODES = frozenset({"absw", "absl", "pcdisp", "pcindex"})
WRITE_MODES = frozenset({
    "ind", "postinc", "predec", "disp", "index", "absw", "absl",
})

ALLOWED_RDWR = frozenset({"rd8", "rd16", "rd32", "wr8", "wr16", "wr32"})
ALLOWED_DIVIDE_TRAP = frozenset({"m68k_divide_by_zero"})
COMPILER_RUNTIME = frozenset({"memset", "memcpy", "__stack_chk_fail"})
UNDEFINED_GAME = frozenset({
    "m68k_sync", "m68k_jump", "m68k_trap", "rom", "rom_size", "ram",
    "io_read8", "io_read16", "io_write8", "io_write16",
}) | COMPILER_RUNTIME
UNDEFINED_HARNESS = ALLOWED_RDWR | {"m68k_sync", "m68k_jump", "m68k_trap"} \
    | COMPILER_RUNTIME
UBSAN_HANDLERS = (
    "add_overflow", "sub_overflow", "mul_overflow", "negate_overflow",
    "divrem_overflow", "shift_out_of_bounds", "out_of_bounds",
    "type_mismatch_v1", "pointer_overflow", "load_invalid_value",
    "builtin_unreachable", "implicit_conversion", "nonnull_arg",
    "vla_bound_not_positive", "float_cast_overflow", "alignment_assumption",
    "invalid_builtin", "function_type_mismatch", "missing_return",
    "nonnull_return_v1", "nullability_arg", "nullability_return_v1",
)
UNDEFINED_SANITIZER = UNDEFINED_HARNESS | {
    "__ubsan_handle_%s_abort" % name for name in UBSAN_HANDLERS
} | {
    "__asan_init", "__asan_version_mismatch_check_v8",
    "__asan_register_elf_globals", "__asan_unregister_elf_globals",
    "__asan_register_globals", "__asan_unregister_globals",
    "__asan_before_dynamic_init", "__asan_after_dynamic_init",
    "__asan_handle_no_return", "__asan_option_detect_stack_use_after_return",
    "__asan_memcpy", "__asan_memset", "__asan_memmove",
    "__asan_alloca_poison", "__asan_allocas_unpoison",
    "__asan_report_load_n", "__asan_report_store_n",
    "__asan_loadN", "__asan_storeN",
    "__sanitizer_cov_trace_pc_guard", "__sanitizer_cov_trace_pc_guard_init",
    # ubsan's check that the _Noreturn m68k_trap does not return; it has no
    # _abort variant.
    "__ubsan_handle_builtin_unreachable",
} | {
    "__asan_report_%s%d" % (kind, size)
    for kind in ("load", "store") for size in (1, 2, 4, 8, 16)
} | {
    "__asan_%s%d" % (kind, size)
    for kind in ("load", "store") for size in (1, 2, 4, 8, 16)
} | {
    "__asan_stack_malloc_%d" % index for index in range(11)
} | {
    "__asan_stack_free_%d" % index for index in range(11)
} | {
    "__asan_set_shadow_%02x" % value for value in (0, 0xf1, 0xf2, 0xf3,
                                                    0xf5, 0xf8)
}
SANITIZER_DEFINED = frozenset({
    "___asan_globals_registered", "__start_asan_globals",
    "__stop_asan_globals", "__start___sancov_guards",
    "__stop___sancov_guards",
})

INSN_RE = re.compile(r"INSN\(0x([0-9A-Fa-f]+),\s*(\d+)\)")

class VerifyError(Exception):
    pass


def address(text):
    try:
        value = int(text, 16)
    except (TypeError, ValueError):
        raise VerifyError("invalid address %r" % (text,))
    return value & 0xFFFFFF


def read_rom():
    try:
        with open(ROM, "rb") as handle:
            return handle.read()
    except OSError as error:
        raise VerifyError("cannot read the ROM: %s" % error)


def iter_functions(path):
    try:
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
    except OSError as error:
        raise VerifyError("cannot read %s: %s" % (path, error))
    key = text.find('"functions"')
    if key < 0:
        raise VerifyError("%s has no functions array" % path)
    position = text.index("[", key) + 1
    decoder = json.JSONDecoder()
    length = len(text)
    while True:
        while position < length and text[position] in " \t\r\n,":
            position += 1
        if position >= length or text[position] == "]":
            return
        try:
            item, position = decoder.raw_decode(text, position)
        except ValueError as error:
            raise VerifyError("%s: %s" % (path, error))
        if not isinstance(item, dict) or "address" not in item:
            raise VerifyError("%s has a malformed function entry" % path)
        yield item


def _load_function_once(entry):
    try:
        with open(FUNCTIONS_JSON, "r", encoding="utf-8") as handle:
            text = handle.read()
    except OSError:
        text = None
    if text is not None:
        marker = '{"address":%d,"end":' % entry
        position = text.find(marker)
        if position >= 0:
            depth = 0
            index = position
            length = len(text)
            while index < length:
                char = text[index]
                if char == "{":
                    depth += 1
                elif char == "}":
                    depth -= 1
                    if depth == 0:
                        try:
                            return json.loads(text[position:index + 1])
                        except ValueError as error:
                            raise VerifyError("malformed function metadata: "
                                              "%s" % error)
                index += 1
            raise VerifyError("unterminated function metadata")
    try:
        for item in iter_functions(FUNCTIONS_JSON):
            if item.get("address") == entry:
                return item
    except (KeyError, TypeError) as error:
        raise VerifyError("malformed function metadata: %s" % error)
    return None


def load_function(entry):
    last = None
    for _attempt in range(4):
        try:
            return _load_function_once(entry)
        except VerifyError as error:
            last = error
            time.sleep(0.25)
    raise last


_FUNCTION_TABLE_CACHE = {}


def function_table_entries():
    key = os.path.abspath(FUNCTIONS_JSON)
    cached = _FUNCTION_TABLE_CACHE.get(key)
    if cached is not None:
        return cached
    entries = {item["address"] for item in iter_functions(FUNCTIONS_JSON)}
    table_path = os.path.join(os.path.dirname(FUNCTIONS_JSON),
                              "gen_functab.c")
    try:
        with open(table_path, "r", encoding="utf-8") as handle:
            text = handle.read()
    except OSError:
        text = ""
    for match in re.finditer(r"\{\s*0x([0-9A-Fa-f]+)u\s*,\s*fn_", text):
        entries.add(int(match.group(1), 16))
    _FUNCTION_TABLE_CACHE[key] = entries
    return entries


@functools.cache
def jump_tables():
    """{site: (table bases, targets)} of the calls and jumps through a proven table."""
    with open(os.path.join(DB, "tables.txt"), encoding="utf-8") as handle:
        records = [line.split() for line in handle if line.strip() and line[0] != "#"]
    return {int(site, 16): (frozenset(int(base, 16) for base in bases.split(",")),
                            frozenset(int(target, 16) for target in targets))
            for site, bases, *targets in records}


class FunctionInfo:
    __slots__ = (
        "entry", "record", "addresses", "costs", "insns", "edges", "loops",
        "reasons", "ok", "memory_uses", "branch_edges", "branches", "exits",
        "exit_map", "exit_targets", "computed_sites", "computed_targets",
        "rom",
    )

    def __init__(self, entry, record, rom):
        self.entry = entry
        self.record = record
        self.rom = rom
        self.addresses = []
        self.costs = []
        self.insns = {}
        self.edges = []
        self.loops = []
        self.reasons = []
        self.memory_uses = 0
        self.branch_edges = 0
        self.branches = 0
        self.exits = []
        self.exit_map = {}
        self.exit_targets = set()
        self.computed_sites = set()
        self.computed_targets = {}
        self.ok = False
        self._build(rom)

    def _build(self, rom):
        record = self.record
        for item in record["instructions"]:
            addr = item["address"]
            try:
                insn = decode(addr)
            except Exception as error:
                self.reasons.append("cannot decode %06X: %s" % (addr, error))
                return
            self.addresses.append(addr)
            self.costs.append(item["cost"])
            self.insns[addr] = insn

        if record["shared"]:
            self.reasons.append("shared by %d other function(s)"
                                % record["shared"])
        if record["ram"]:
            self.reasons.append("in a RAM segment")
        if record["writes_sr"]:
            self.reasons.append("writes SR")
        if record["calls"]:
            self.reasons.append("makes %d call(s)" % len(record["calls"]))
        exits = record["exits"]
        if not exits:
            self.reasons.append("has no exit")
        table_entries = function_table_entries()
        recovered_targets = {site: targets for site, (_bases, targets) in jump_tables().items()}
        for exit_item in exits:
            site = exit_item["site"]
            kind = exit_item["kind"]
            if kind == "rts":
                self.exits.append({"site": site, "kind": "return",
                                   "target": 0})
                continue
            if kind == "jump" and "target" not in exit_item:
                insn = self.insns.get(site)
                if insn is not None and insn.flow == "jumpind":
                    self.exits.append({"site": site, "kind": "computed",
                                       "target": 0})
                    self.computed_sites.add(site)
                    self.computed_targets[site] = tuple(sorted(
                        recovered_targets.get(site, ())))
                    continue
            if kind != "tail":
                if kind == "jump" and "target" in exit_item:
                    self.reasons.append(
                        "exit %06X is a jump to %06X, not an entry"
                        % (site, exit_item["target"]))
                else:
                    self.reasons.append("exit %06X is %s, not rts"
                                        % (site, kind))
                continue
            target = exit_item.get("target")
            if not isinstance(target, int) or target not in table_entries:
                self.reasons.append(
                    "exit %06X jumps out to %06X, not a function table entry"
                    % (site, target if isinstance(target, int) else 0))
                continue
            insn = self.insns.get(site)
            if insn is None:
                self.reasons.append("exit %06X is not an instruction of the "
                                    "function" % site)
                continue
            next_addr = (site + insn.length) & 0xFFFFFF
            if insn.flow == "next":
                exit_kind = "fall" if target == next_addr else "jump"
            elif insn.flow == "cond":
                branch_target = insn.target & 0xFFFFFF
                if target == branch_target and target != next_addr:
                    exit_kind = "jump"
                elif target == next_addr:
                    exit_kind = "fall"
                else:
                    exit_kind = "jump"
            elif insn.flow == "jump":
                exit_kind = "jump"
            else:
                exit_kind = "fall" if target == next_addr else "jump"
            self.exits.append({"site": site, "kind": exit_kind,
                               "target": target})
            self.exit_map[(site, target)] = exit_kind
            self.exit_targets.add(target)
        if record["hardware"] == "yes":
            self.reasons.append("accesses a static hardware address")

        address_set = set(self.addresses)
        edge_pairs = []
        for addr in self.addresses:
            insn = self.insns[addr]
            if insn.op in FORBIDDEN_OPS:
                self.reasons.append("contains %s" % insn.op.upper())
            if insn.op in ("bcc", "dbcc"):
                self.branches += 1
            for operand in (insn.src, insn.dst):
                if operand is None:
                    continue
                if operand.mode in ABSOLUTE_MODES:
                    value = operand.value & 0xFFFFFF
                    if not (value < len(rom) or value >= RAM_BASE):
                        self.reasons.append(
                            "absolute address %06X of %06X is outside ROM/RAM"
                            % (value, addr))
                if operand.mode in WRITE_MODES:
                    self.memory_uses += 1
            if (insn.dst is not None and insn.dst.mode in ("absw", "absl")
                    and insn.op not in READ_ONLY_DST_OPS):
                value = insn.dst.value & 0xFFFFFF
                if value < len(rom):
                    self.reasons.append("%06X writes to ROM address %06X"
                                        % (addr, value))
            if insn.flow == "next":
                target = addr + insn.length
                if target in address_set:
                    edge_pairs.append((addr, target))
                elif (addr, target) not in self.exit_map:
                    self.reasons.append("falls out of the function at %06X"
                                        % addr)
            elif insn.flow == "cond":
                target = addr + insn.length
                if target in address_set:
                    edge_pairs.append((addr, target))
                elif (addr, target) not in self.exit_map:
                    self.reasons.append("falls out of the function at %06X"
                                        % addr)
                branch_target = insn.target & 0xFFFFFF
                if branch_target in address_set:
                    edge_pairs.append((addr, branch_target))
                elif (addr, branch_target) not in self.exit_map:
                    self.reasons.append("branch at %06X leaves the function"
                                        % addr)
            elif insn.flow == "jump":
                target = insn.target & 0xFFFFFF
                if target in address_set:
                    edge_pairs.append((addr, target))
                elif (addr, target) not in self.exit_map:
                    self.reasons.append("jump at %06X leaves the function"
                                        % addr)
            elif insn.flow == "jumpind":
                pass
            elif insn.flow == "ret":
                pass
            else:
                self.reasons.append("unknown flow %s at %06X"
                                    % (insn.flow, addr))
        seen = set()
        for pair in edge_pairs:
            if pair in seen:
                continue
            seen.add(pair)
            self.edges.append(pair)
        self.edges.sort()
        successors = {}
        for source, target in self.edges:
            successors.setdefault(source, []).append(target)
        for source, target in self.edges:
            if target <= source and reaches(successors, target, source):
                self.loops.append((target, source))
        self.branch_edges = len(self.edges)
        self.ok = not self.reasons


def reaches(successors, start, goal):
    seen = {start}
    stack = [start]
    while stack:
        node = stack.pop()
        if node == goal:
            return True
        for target in successors.get(node, ()):
            if target not in seen:
                seen.add(target)
                stack.append(target)
    return False


def cycle_without_sync(info, sync):
    nodes = [addr for addr in info.addresses if addr not in sync]
    adjacency = {addr: [] for addr in nodes}
    for source, target in info.edges:
        if source in sync or target in sync:
            continue
        if source in adjacency and target in adjacency:
            adjacency[source].append(target)
    indegree = {addr: 0 for addr in nodes}
    for targets in adjacency.values():
        for target in targets:
            indegree[target] += 1
    ready = [addr for addr in nodes if indegree[addr] == 0]
    processed = 0
    while ready:
        node = ready.pop()
        processed += 1
        for target in adjacency[node]:
            indegree[target] -= 1
            if indegree[target] == 0:
                ready.append(target)
    if processed == len(nodes):
        return None
    for addr in nodes:
        if indegree[addr] > 0:
            return addr
    return nodes[0]


def callers_map(path):
    callers = {}
    for item in iter_functions(path):
        caller = item["address"]
        targets = [call["target"] for call in item["calls"]]
        targets.extend(exit_item.get("target")
                       for exit_item in item["exits"]
                       if exit_item["kind"] == "tail")
        for target in targets:
            if not isinstance(target, int):
                continue
            callers.setdefault(target, set()).add(caller)
    return {target: sorted(entries) for target, entries in callers.items()}


def column_map(path):
    mapping = {}
    try:
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except OSError:
        return mapping
    for line in lines:
        text = line.split("#", 1)[0].strip()
        if not text:
            continue
        fields = text.split()
        if len(fields) < 2:
            continue
        try:
            mapping[int(fields[0], 16) & 0xFFFFFF] = fields[1]
        except ValueError:
            continue
    return mapping


def mask_c(text):
    output = list(text)
    index = 0
    length = len(text)
    while index < length:
        char = text[index]
        if char == "/" and index + 1 < length and text[index + 1] == "/":
            while index < length and text[index] != "\n":
                output[index] = " "
                index += 1
            continue
        if char == "/" and index + 1 < length and text[index + 1] == "*":
            output[index] = " "
            output[index + 1] = " "
            index += 2
            while index < length:
                if (text[index] == "*" and index + 1 < length
                        and text[index + 1] == "/"):
                    output[index] = " "
                    output[index + 1] = " "
                    index += 2
                    break
                if text[index] != "\n":
                    output[index] = " "
                index += 1
            continue
        if char in "\"'":
            quote = char
            output[index] = " "
            index += 1
            while index < length:
                if text[index] == "\\":
                    if text[index] != "\n":
                        output[index] = " "
                    index += 1
                    if index < length:
                        if text[index] != "\n":
                            output[index] = " "
                        index += 1
                    continue
                if text[index] == quote:
                    output[index] = " "
                    index += 1
                    break
                if text[index] != "\n":
                    output[index] = " "
                index += 1
            continue
        index += 1
    return "".join(output)


def matching_brace(masked, start):
    depth = 0
    for index in range(start, len(masked)):
        char = masked[index]
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return index
    return None


def extract_definition(text, fn):
    masked = mask_c(text)
    pattern = re.compile(
        r"^void\s+(?:fn|orig)_%06X\s*\(\s*struct\s+cpu\s*\*\s*c\s*\)\s*$"
        % fn, re.M)
    match = pattern.search(masked)
    if match is None:
        return None
    brace = text.find("{", match.end())
    if brace < 0:
        return None
    close = matching_brace(masked, brace)
    if close is None:
        return None
    body = text[match.start():close + 1]
    body = re.sub(r"^void\s+(?:fn|orig)_%06X" % fn,
                  "void orig_%06X" % fn, body, count=1, flags=re.M)
    return body


def verify_body_identity(body, info):
    found = INSN_RE.findall(body)
    if len(found) != len(info.addresses):
        return "has %d INSN lines, the analysis has %d instructions" % (
            len(found), len(info.addresses))
    for (text_address, text_cost), addr, cost in zip(
            found, info.addresses, info.costs):
        if int(text_address, 16) != addr:
            return "INSN address %s where the analysis has %06X" % (
                text_address, addr)
        if int(text_cost) != cost:
            return "INSN cost %s at %06X where the analysis has %d" % (
                text_cost, addr, cost)
    return None


def find_original(entry, info):
    for name in sorted(os.listdir(GEN)):
        if not re.fullmatch(r"gen_\d{3}\.c", name):
            continue
        path = os.path.join(GEN, name)
        try:
            with open(path, "r", encoding="utf-8") as handle:
                text = handle.read()
        except OSError:
            continue
        body = extract_definition(text, entry)
        if body is None:
            continue
        problem = verify_body_identity(body, info)
        if problem is None:
            return body
    raise VerifyError("cannot find the translated body of %06X" % entry)


def parse_states(path, rom_size):
    states = []
    if not os.path.isfile(path):
        return states
    with open(path, "r", encoding="utf-8") as handle:
        lines = handle.read().splitlines()
    for number, line in enumerate(lines, 1):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        tokens = [item for item in re.split(r"[\s;,]+", line) if item]
        constraints = []
        for token in tokens:
            constraints.extend(parse_state_token(token, path, number))
        states.append(constraints)
    return states


def _number(text):
    return int(text, 0) if text.lower().startswith("0x") else int(text, 0)


def parse_state_token(token, path, number):
    def error(message):
        raise VerifyError("%s:%d: %s" % (path, number, message))

    match = re.fullmatch(r"d([0-7])(?:\.([lwb]))?=(\S+)", token)
    if match:
        reg = int(match.group(1))
        size = match.group(2) or "l"
        try:
            value = _number(match.group(3))
        except ValueError:
            error("invalid number in %r" % token)
        limit = {"b": 0xFF, "w": 0xFFFF, "l": 0xFFFFFFFF}[size]
        if not 0 <= value <= limit:
            error("%r does not fit in %s" % (token, size))
        kind = {"l": 0, "w": 1, "b": 2}[size]
        return [(kind, reg, value)]
    match = re.fullmatch(r"a([0-7])=(\S+)", token)
    if match:
        reg = int(match.group(1))
        value_text = match.group(2)
        if value_text.startswith("ram+"):
            try:
                offset = _number(value_text[4:])
            except ValueError:
                error("invalid RAM offset in %r" % token)
            if offset > 0xFFFE or offset & 1:
                error("RAM offset must be even and at most FFFE")
            return [(4, reg, offset)]
        if value_text.startswith("rom+"):
            try:
                offset = _number(value_text[4:])
            except ValueError:
                error("invalid ROM offset in %r" % token)
            if offset & 1 or offset >= os.path.getsize(ROM) - 1:
                error("ROM offset must be even and inside the ROM")
            return [(5, reg, offset)]
        try:
            value = _number(value_text)
        except ValueError:
            error("invalid address in %r" % token)
        if not 0 <= value <= 0xFFFFFFFF:
            error("%r does not fit in 32 bits" % token)
        return [(3, reg, value)]
    match = re.fullmatch(r"ccr=(0x[0-9A-Fa-f]+|\d+)", token)
    if match:
        try:
            value = _number(match.group(1))
        except ValueError:
            error("invalid CCR in %r" % token)
        if not 0 <= value <= 0x1F:
            error("CCR has five bits")
        return [(6, 0, value)]
    match = re.fullmatch(r"ram\[(0x[0-9A-Fa-f]+|\d+)\]=(\S+)", token)
    if match:
        try:
            offset = _number(match.group(1))
            value = _number(match.group(2))
        except ValueError:
            error("invalid RAM byte in %r" % token)
        if not 0 <= offset <= 0xFFFF:
            error("RAM offset must be 0000-FFFF")
        if not 0 <= value <= 0xFF:
            error("RAM byte out of range")
        return [(7, offset, value)]
    match = re.fullmatch(r"ramw\[(0x[0-9A-Fa-f]+|\d+)\]=(\S+)", token)
    if match:
        try:
            offset = _number(match.group(1))
            value = _number(match.group(2))
        except ValueError:
            error("invalid RAM word in %r" % token)
        if offset > 0xFFFE or offset & 1:
            error("RAM word offset must be even and at most FFFE")
        if not 0 <= value <= 0xFFFF:
            error("RAM word out of range")
        return [(8, offset, value)]
    match = re.fullmatch(r"raml\[(0x[0-9A-Fa-f]+|\d+)\]=(\S+)", token)
    if match:
        try:
            offset = _number(match.group(1))
            value = _number(match.group(2))
        except ValueError:
            error("invalid RAM long in %r" % token)
        if offset > 0xFFFC or offset & 1:
            error("RAM long offset must be even and at most FFFC")
        if not 0 <= value <= 0xFFFFFFFF:
            error("RAM long out of range")
        return [(9, offset, value)]
    error("unknown constraint %r" % token)


class Candidate:
    __slots__ = ("source_path", "source", "sync", "directed", "writer_lines")


def sync_list(text):
    points = []
    for item in (text or "").split(","):
        item = item.strip()
        if item:
            points.append(address(item))
    if len(set(points)) != len(points):
        raise VerifyError("duplicate sync address in %r" % text)
    return sorted(points)


def replacements():
    rows = {}
    with open(REPLACEMENTS, "r", encoding="utf-8") as handle:
        for line in handle:
            fields = line.split()
            if len(fields) == 3:
                rows[address(fields[0])] = sync_list(fields[2][len("sync="):])
    return rows


def load_candidate(fn, rom_size):
    rows = replacements()
    if fn not in rows:
        raise VerifyError("add '%06X hand_%06X sync=...' to src/game/replacements.txt"
                          % (fn, fn))
    candidate = Candidate()
    candidate.source_path = os.path.join(HAND_DIR, "fn_%06X.c" % fn)
    try:
        with open(candidate.source_path, "r", encoding="utf-8") as handle:
            candidate.source = handle.read()
    except (OSError, UnicodeDecodeError) as error:
        raise VerifyError("cannot read %s: %s" % (candidate.source_path, error))
    candidate.sync = rows[fn]
    if fn in candidate.sync:
        raise VerifyError("the sync list names the entry %06X; the entry is "
                          "always a sync point" % fn)
    states = os.path.join(HAND_DIR, "fn_%06X.states.txt" % fn)
    candidate.directed = (parse_states(states, rom_size)
                          if os.path.isfile(states) else [])
    candidate.writer_lines = len(candidate.directed)
    return candidate


C_KEYWORDS = frozenset((
    "auto break case char const continue default do double else enum extern "
    "float for goto if inline int long register restrict return short signed "
    "sizeof static struct switch typedef union unsigned void volatile while "
    "_Bool asm typeof typeof_unqual"
).split())
PUNCTUATORS = (
    "...", "<<=", ">>=", "->", "++", "--", "<<", ">>", "<=", ">=", "==",
    "!=", "&&", "||", "*=", "/=", "%=", "+=", "-=", "&=", "^=", "|=", "##",
    "[", "]", "(", ")", "{", "}", ".", "&", "*", "+", "-", "~", "!", "/",
    "%", "<", ">", "^", "|", "?", ":", ";", "=", ",", "#",
)
DIGRAPHS = ("<:", ":>", "<%", "%>", "%:")
IDENT_RE = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
NUMBER_RE = re.compile(r"\.?[0-9](?:[eEpP][+-]|[A-Za-z0-9_.])*")
HEX_SYNC_RE = re.compile(r"0x[0-9A-Fa-f]+")


class Token:
    __slots__ = ("kind", "text", "line", "start", "end", "first")

    def __init__(self, kind, text, line, start, end, first):
        self.kind = kind
        self.text = text
        self.line = line
        self.start = start
        self.end = end
        self.first = first


class LintError(Exception):
    pass


def lex_c(text, strict):
    tokens = []
    index = 0
    length = len(text)
    line = 1
    first = True
    while index < length:
        char = text[index]
        if char == "\n":
            line += 1
            first = True
            index += 1
            continue
        if char in " \t\r\f\v":
            index += 1
            continue
        if not strict and text.startswith("\\\n", index):
            index += 2
            continue
        if text.startswith("//", index):
            end = text.find("\n", index)
            index = length if end < 0 else end
            continue
        if text.startswith("/*", index):
            end = text.find("*/", index + 2)
            if end < 0:
                raise LintError("line %d: unterminated comment" % line)
            line += text.count("\n", index, end)
            index = end + 2
            continue
        if strict:
            if text.startswith("??", index):
                raise LintError("line %d: '??' (a trigraph in strict C "
                                "modes)" % line)
            for digraph in DIGRAPHS:
                if text.startswith(digraph, index):
                    raise LintError("line %d: digraph %r" % (line, digraph))
            if ord(char) > 127:
                raise LintError("line %d: non-ASCII character outside a "
                                "comment" % line)
        match = IDENT_RE.match(text, index)
        if match:
            word = match.group(0)
            end = match.end()
            if not (word in ("L", "u", "U", "u8") and end < length
                    and text[end] in "\"'"):
                tokens.append(Token("id", word, line, index, end, first))
                first = False
                index = end
                continue
            index = end
            char = text[index]
        match = NUMBER_RE.match(text, index)
        if match:
            tokens.append(Token("num", match.group(0), line, index,
                                match.end(), first))
            first = False
            index = match.end()
            continue
        if char in "\"'":
            end = index + 1
            while end < length and text[end] != char:
                if text[end] == "\n":
                    raise LintError("line %d: unterminated literal" % line)
                end += 2 if text[end] == "\\" else 1
            tokens.append(Token("str" if char == '"' else "chr",
                                text[index:end + 1], line, index, end + 1,
                                first))
            first = False
            index = end + 1
            continue
        for punctuator in PUNCTUATORS:
            if text.startswith(punctuator, index):
                tokens.append(Token("punct", punctuator, line, index,
                                    index + len(punctuator), first))
                first = False
                index += len(punctuator)
                break
        else:
            raise LintError("line %d: unexpected character %r"
                            % (line, char))
    return tokens


def original_registers(info):
    used = {("a", 7)}
    for insn in info.insns.values():
        for operand in (insn.src, insn.dst):
            if operand is None:
                continue
            if operand.mode == "dreg":
                used.add(("d", operand.reg))
            elif operand.mode in ("areg", "ind", "postinc", "predec", "disp",
                                  "index"):
                used.add(("a", operand.reg))
            if operand.mode in ("index", "pcindex"):
                used.add(("a" if operand.xareg else "d", operand.xreg))
        for register in insn.extra.get("regs", []):
            used.add(("a", register - 8) if register >= 8 else ("d", register))
    return used


def directive_lines(tokens):
    lines = {}
    for token in tokens:
        lines.setdefault(token.line, []).append(token)
    return {line: items for line, items in lines.items()
            if items[0].first and items[0].text == "#"}


def sync_and_register_errors(source, fn, declared_sync, registers):
    tokens = lex_c(source, strict=True)
    directives = directive_lines(tokens)
    code = [token for token in tokens if token.line not in directives]
    errors = []
    for kind, index in sorted(set(re.findall(r"c->([da])\[(\w+)\]", source))):
        if not re.fullmatch(r"[0-7]", index) \
                or (kind, int(index)) not in registers:
            errors.append("uses %s%s, a register the original never reads or "
                          "writes (its value in the game is not what the "
                          "harness generates)" % (kind, index))

    hand_name = "hand_%06X" % fn
    found = []
    for position, token in enumerate(code):
        if token.text != "SYNC":
            continue
        argument = code[position + 2] if position + 2 < len(code) else None
        closing = code[position + 3] if position + 3 < len(code) else None
        if position + 1 >= len(code) or code[position + 1].text != "(" \
                or argument is None or closing is None \
                or closing.text != ")" \
                or not HEX_SYNC_RE.fullmatch(argument.text):
            errors.append("line %d: SYNC argument is not a hexadecimal "
                          "address literal" % token.line)
            continue
        found.append(int(argument.text, 16) & 0xFFFFFF)
    declared = set(declared_sync) | {fn}
    for point in sorted(set(found) - declared):
        errors.append("SYNC(0x%06X) is not declared in the sync list"
                      % point)
    for point in sorted(declared - set(found)):
        errors.append("declared sync point 0x%06X has no SYNC" % point)
    for position, token in enumerate(code):
        if token.text == hand_name and position + 1 < len(code) \
                and code[position + 1].text == "(":
            body = position
            while body < len(code) and code[body].text != "{":
                body += 1
            expected = ["SYNC", "(", None, ")", ";"]
            window = code[body + 1:body + 6]
            if len(window) != 5 or any(
                    want is not None and item.text != want
                    for want, item in zip(expected, window)) \
                    or not HEX_SYNC_RE.fullmatch(window[2].text) \
                    or int(window[2].text, 16) & 0xFFFFFF != fn:
                errors.append("the first statement is not SYNC(0x%06X);"
                              % fn)
            break
    return errors


def candidate_lines_of_expansion(expanded, copy_path):
    lines = []
    current = None
    target = os.path.realpath(copy_path)
    marker = re.compile(r'^#\s*(?:line\s+)?(\d+)\s+"([^"]*)"')
    number = 0
    for raw in expanded.splitlines():
        match = marker.match(raw)
        if match:
            number = int(match.group(1))
            name = match.group(2)
            current = os.path.realpath(name) if name and not name.startswith(
                "<") else name
            continue
        if raw.lstrip().startswith("#"):
            if current == target:
                lines.append((number, raw))
            number += 1
            continue
        if current == target:
            lines.append((number, raw))
        number += 1
    return lines


_JUMP_TO_PREFIX = ["do", "{", "(", "c", ")", "->", "pc", "=", "("]
_JUMP_TO_MIDDLE = ["&", "0xFFFFFFu", ";", "(", "c", ")", "->", "jump_from",
                   "=", "("]
_JUMP_TO_SUFFIX = [";", "(", "c", ")", "->", "jump_kind", "="]
_JUMP_TO_TAIL = [";", "__attribute__", "(", "(", "musttail", ")", ")",
                 "return", "m68k_jump", "(", "(", "c", ")", ")", ";", "}",
                 "while", "(", "0", ")", ";"]


def _balanced_close(tokens, open_index):
    depth = 0
    for position in range(open_index, len(tokens)):
        text = tokens[position].text
        if text == "(":
            depth += 1
        elif text == ")":
            depth -= 1
            if depth == 0:
                return position
    return None


def _match_texts(tokens, start, texts):
    if start + len(texts) > len(tokens):
        return False
    return all(tokens[start + offset].text == text
               for offset, text in enumerate(texts))


def strip_jump_to_expansions(tokens):
    kept = []
    index = 0
    while index < len(tokens):
        if _match_texts(tokens, index, _JUMP_TO_PREFIX):
            target_open = index + 8
            target_close = _balanced_close(tokens, target_open)
            middle = target_close + 1 if target_close is not None else -1
            if middle >= 0 and _match_texts(tokens, middle,
                                            _JUMP_TO_MIDDLE):
                origin_open = middle + len(_JUMP_TO_MIDDLE) - 1
                origin_close = _balanced_close(tokens, origin_open)
                suffix = origin_close + 1 if origin_close is not None else -1
                if suffix >= 0 and _match_texts(tokens, suffix,
                                                _JUMP_TO_SUFFIX):
                    jump_kind = suffix + len(_JUMP_TO_SUFFIX)
                    tail = jump_kind + 1
                    if (jump_kind < len(tokens)
                            and tokens[jump_kind].kind == "chr"
                            and _match_texts(tokens, tail, _JUMP_TO_TAIL)):
                        end = tail + len(_JUMP_TO_TAIL)
                        target_tokens = tokens[target_open + 1:target_close]
                        if not (len(target_tokens) == 1
                                and target_tokens[0].kind == "num"):
                            kept.extend(target_tokens)
                        index = end
                        continue
        kept.append(tokens[index])
        index += 1
    return kept


def hand_seed_literals(expanded, copy_path):
    tokens = preprocessed_code_tokens(expanded, copy_path)
    exempt = call_argument_indices(tokens, ("CHARGE", "m68k_charge",
                                            "m68k_refresh_skip"))
    values = set()
    for index, token in enumerate(tokens):
        if token.kind != "num" or index in exempt:
            continue
        value = integer_literal_value(token.text)
        if value is not None:
            values.add(value)
    return values


def _fold_apply(op, left, right):
    if op == "+":
        return (left + right) & 0xFFFFFFFF
    if op == "-":
        return (left - right) & 0xFFFFFFFF
    if op == "*":
        return (left * right) & 0xFFFFFFFF
    if op in ("/", "%"):
        if right == 0:
            return None
        return (left // right if op == "/" else left % right) & 0xFFFFFFFF
    if op in ("<<", ">>"):
        if right >= 32:
            return None
        return ((left << right) & 0xFFFFFFFF) if op == "<<" \
            else (left >> right)
    if op == "&":
        return left & right
    if op == "|":
        return left | right
    if op == "^":
        return left ^ right
    if op == "==":
        return int(left == right)
    if op == "!=":
        return int(left != right)
    if op == "<":
        return int(left < right)
    if op == "<=":
        return int(left <= right)
    if op == ">":
        return int(left > right)
    if op == ">=":
        return int(left >= right)
    if op == "&&":
        return int(bool(left) and bool(right))
    if op == "||":
        return int(bool(left) or bool(right))
    return None


def preprocessed_code_tokens(expanded, copy_path):
    lines = candidate_lines_of_expansion(expanded, copy_path)
    by_line = {}
    for number, raw in lines:
        if raw.lstrip().startswith("#"):
            continue
        by_line[number] = by_line.get(number, "") + " " + raw
    last = max(by_line) if by_line else 0
    text = "\n".join(by_line.get(number, "")
                     for number in range(1, last + 1))
    try:
        tokens = lex_c(text, strict=False)
    except LintError:
        return []
    return strip_jump_to_expansions(tokens)


def _matching_close(tokens, open_index):
    opening = tokens[open_index].text
    closing = {"(": ")", "{": "}", "[": "]"}[opening]
    depth = 0
    for pos in range(open_index, len(tokens)):
        text = tokens[pos].text
        if text == opening:
            depth += 1
        elif text == closing:
            depth -= 1
            if depth == 0:
                return pos
    return None


FOLD_CAST_WORDS = frozenset({
    "int", "unsigned", "signed", "long", "short", "char", "const",
    "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t",
    "uint32_t", "uint64_t", "intptr_t", "uintptr_t", "size_t",
})


def _split_args(tokens, open_index, close_index):
    segments = []
    start = open_index + 1
    depth = 0
    for pos in range(open_index + 1, close_index):
        text = tokens[pos].text
        if text in "([{":
            depth += 1
        elif text in ")]}":
            depth -= 1
        elif text == "," and depth == 0:
            segments.append((start, pos))
            start = pos + 1
    segments.append((start, close_index))
    return segments


def _strip_arg_tokens(items):
    kept = []
    for token in items:
        if token.text in ("(", ")"):
            continue
        if token.kind == "id" and token.text in FOLD_CAST_WORDS:
            continue
        kept.append(token)
    return kept


def clock_accumulator_contexts(tokens):
    scopes = []
    i = 0
    header_start = 0
    while i < len(tokens):
        token = tokens[i]
        if token.text == "{":
            close = _matching_close(tokens, i)
            if close is None:
                break
            header = tokens[header_start:i]
            open_paren = None
            close_paren = None
            if i > 0 and tokens[i - 1].text == ")":
                depth = 0
                for pos in range(i - 1, header_start - 1, -1):
                    if tokens[pos].text == ")":
                        depth += 1
                    elif tokens[pos].text == "(":
                        depth -= 1
                        if depth == 0:
                            open_paren = pos
                            close_paren = i - 1
                            break
            name = None
            if open_paren is not None and open_paren > header_start:
                candidate = tokens[open_paren - 1]
                if candidate.kind == "id":
                    name = candidate.text
            is_static = any(item.text == "static" for item in header)
            params = []

            if open_paren is not None:
                for index, (start, end) in enumerate(
                        _split_args(tokens, open_paren, close_paren)):
                    segment = tokens[start:end]
                    if not segment:
                        continue
                    has_int = any(item.text == "int" for item in segment)
                    has_star = any(item.text == "*" for item in segment)
                    if has_int and has_star and segment[-1].kind == "id":
                        params.append({
                            "name": segment[-1].text,
                            "index": start + len(segment) - 1,
                            "param_index": index,
                        })
            scopes.append({
                "name": name,
                "name_index": open_paren - 1 if open_paren else None,
                "static": is_static,
                "body_start": i,
                "body_end": close,
                "params": params,
            })
            i = close + 1
            header_start = i
            continue
        if token.text == ";":
            header_start = i + 1
        i += 1

    variables = []
    for scope in scopes:
        for param in scope["params"]:
            variables.append({
                "name": param["name"], "scope": scope,
                "decl": {param["index"]}, "param": True,
                "helper": scope, "param_index": param["param_index"],
            })
        for pos in range(scope["body_start"] + 1, scope["body_end"]):
            token = tokens[pos]
            if token.text != "int" or pos + 1 >= scope["body_end"]:
                continue
            nxt = tokens[pos + 1]
            if nxt.kind != "id" or nxt.text in C_KEYWORDS:
                continue
            if pos + 2 < scope["body_end"] and tokens[pos + 2].text == "(":
                continue
            variables.append({
                "name": nxt.text, "scope": scope, "decl": {pos + 1},
                "param": False, "helper": None, "param_index": None,
            })

    occ_to_var = {}
    for index, var in enumerate(variables):
        scope = var["scope"]
        occurrences = set(var["decl"])
        for pos in range(scope["body_start"] + 1, scope["body_end"]):
            if tokens[pos].kind == "id" and tokens[pos].text == var["name"]:
                occurrences.add(pos)
        var["occurrences"] = occurrences
        for pos in occurrences:
            occ_to_var[pos] = index

    helper_by_name = {}
    for scope in scopes:
        if scope["static"] and scope["name"]:
            helper_by_name[scope["name"]] = scope
    helper_scopes = {id(scope) for scope in helper_by_name.values()}
    helper_param_vars = {}
    for var_index, var in enumerate(variables):
        if var["param"] and var["helper"] is not None and \
                id(var["helper"]) in helper_scopes:
            helper_param_vars[(id(var["helper"]), var["param_index"])] = \
                var_index
    helper_param_set = set(helper_param_vars.values())

    call_arg_to_param = {}
    helper_param_callers = {}
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in helper_by_name:
            continue
        helper = helper_by_name[token.text]
        if index == helper["name_index"] or index + 1 >= len(tokens) or \
                tokens[index + 1].text != "(":
            continue
        close = _matching_close(tokens, index + 1)
        if close is None:
            continue
        for arg_index, (start, end) in enumerate(
                _split_args(tokens, index + 1, close)):
            param = next(
                (item for item in helper["params"]
                 if item["param_index"] == arg_index), None)
            if param is None:
                continue
            target_var = helper_param_vars.get((id(helper), arg_index))
            if target_var is None:
                continue
            items = tokens[start:end]
            if len(items) == 1 and items[0].kind == "id":
                name_index = start
            elif len(items) == 2 and items[0].text == "&" and \
                    items[1].kind == "id":
                name_index = start + 1
            else:
                helper_param_callers.setdefault(target_var, []).append(None)
                continue
            caller_var = occ_to_var.get(name_index)
            call_arg_to_param[name_index] = target_var
            helper_param_callers.setdefault(target_var, []).append(caller_var)

    charge_tokens = set()
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in ("m68k_charge", "CHARGE"):
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        close = _matching_close(tokens, index + 1)
        if close is None:
            continue
        args = _split_args(tokens, index + 1, close)
        if not args:
            continue
        start, end = args[-1]
        kept = _strip_arg_tokens(tokens[start:end])
        if len(kept) == 1 and kept[0].kind == "id":
            for pos in range(start, end):
                if tokens[pos] is kept[0]:
                    charge_tokens.add(pos)
                    break

    base_ok = {}
    arg_deps = {}
    for var_index, var in enumerate(variables):
        ok = not (var["param"] and var_index not in helper_param_set)
        deps = set()
        if ok:
            for pos in var["occurrences"]:
                if pos in var["decl"]:
                    continue
                if pos + 1 < len(tokens) and \
                        tokens[pos + 1].text in ("=", "+="):
                    continue
                if pos in charge_tokens:
                    continue
                if pos in call_arg_to_param:
                    deps.add(call_arg_to_param[pos])
                    continue
                ok = False
                break
        base_ok[var_index] = ok
        arg_deps[var_index] = deps

    qualified = {index for index in range(len(variables))
                 if base_ok[index]}
    while True:
        keep = set()
        for index in qualified:
            if any(dep not in qualified for dep in arg_deps[index]):
                continue
            if index in helper_param_set:
                callers = helper_param_callers.get(index, [])
                if not callers or any(caller is None or caller not in qualified
                                      for caller in callers):
                    continue
            keep.add(index)
        if keep == qualified:
            break
        qualified = keep

    paren_depth = 0
    depths = []
    for token in tokens:
        if token.text in (")", "]"):
            paren_depth = max(0, paren_depth - 1)
        depths.append(paren_depth)
        if token.text in ("(", "["):
            paren_depth += 1

    boundaries = {";", "{", "}", ")", "else", "do"}

    contexts = set()
    for index, token in enumerate(tokens):
        if token.text not in ("=", "+=") or index == 0:
            continue
        lhs_pos = index - 1
        lhs = tokens[lhs_pos]
        var_index = occ_to_var.get(lhs_pos)
        if lhs.kind != "id" or var_index not in qualified:
            continue
        var = variables[var_index]
        rhs_start = index + 1
        depth = 0
        pos = rhs_start
        comma = False
        while pos < len(tokens):
            text = tokens[pos].text
            if text in ("(", "["):
                depth += 1
            elif text in (")", "]"):
                if depth == 0:
                    break
                depth -= 1
            elif text == ";" and depth == 0:
                break
            elif text == "}" and depth == 0:
                break
            elif text == "," and depth == 0:
                comma = True
                break
            pos += 1
        rhs_end = pos
        if rhs_end <= rhs_start or comma:
            continue
        if pos >= len(tokens) or tokens[pos].text != ";":
            continue
        expr_start = lhs_pos - 1 if lhs_pos > 0 and \
            tokens[lhs_pos - 1].text == "*" else lhs_pos
        if depths[expr_start] != 0:
            continue
        if expr_start == 0 or \
                tokens[expr_start - 1].text not in boundaries:
            continue
        question = None
        colon = None
        depth = 0
        for scan in range(rhs_start, rhs_end):
            text = tokens[scan].text
            if text in ("(", "[", "{"):
                depth += 1
            elif text in (")", "]", "}"):
                depth -= 1
            elif text == "?" and depth == 0 and question is None:
                question = scan
            elif text == ":" and depth == 0 and question is not None and \
                    colon is None:
                colon = scan
        if question is not None and colon is not None:
            contexts.add((question + 1, colon))
            contexts.add((colon + 1, rhs_end))
        else:
            contexts.add((rhs_start, rhs_end))
    return contexts

FOLD_BINARY = {
    "||": 4, "&&": 5, "|": 6, "^": 7, "&": 8,
    "==": 9, "!=": 9, "<": 10, "<=": 10, ">": 10, ">=": 10,
    "<<": 11, ">>": 11, "+": 12, "-": 12, "*": 13, "/": 13, "%": 13,
}
FOLD_ASSIGNMENTS = frozenset({"=", "+=", "-=", "*=", "/=", "%=", "<<=",
                              ">>=", "&=", "^=", "|="})
FOLD_CONDITIONAL = 3
FOLD_ASSIGNMENT = 2
FOLD_ASSOCIATIVE = frozenset({"*", "&", "|", "^"})
FOLD_CONTROL_HEADS = frozenset({"if", "while", "switch", "for"})


class FoldNode:
    __slots__ = ("kind", "op", "children", "value", "start", "end",
                 "compound")

    def __init__(self, kind, start, end, value=None, op=None, children=(),
                 compound=False):
        self.kind = kind
        self.op = op
        self.children = children
        self.value = value
        self.start = start
        self.end = end
        self.compound = compound


def _cast_value(words, value):
    bits = 32
    if "char" in words or "int8_t" in words or "uint8_t" in words:
        bits = 8
    elif "short" in words or "int16_t" in words or "uint16_t" in words:
        bits = 16
    unsigned = "unsigned" in words or any(
        word.startswith("uint") or word == "size_t" for word in words)
    value &= (1 << bits) - 1
    if not unsigned and bits < 32 and value & (1 << (bits - 1)):
        value -= 1 << bits
    return value & 0xFFFFFFFF


class FoldParser:
    def __init__(self, tokens):
        self.tokens = tokens

    def text(self, pos, limit):
        return self.tokens[pos].text if pos < limit else None

    def matching(self, open_pos, limit):
        depth = 0
        for pos in range(open_pos, limit):
            text = self.tokens[pos].text
            if text in ("(", "["):
                depth += 1
            elif text in (")", "]"):
                depth -= 1
                if depth == 0:
                    return pos
        return None

    def cast_words(self, pos, limit):
        close = None
        words = []
        for cursor in range(pos + 1, limit):
            token = self.tokens[cursor]
            if token.text == ")":
                close = cursor
                break
            if token.text == "*" or (token.kind == "id" and (
                    token.text in FOLD_CAST_WORDS or token.text == "struct"
                    or (words and words[-1] == "struct"))):
                words.append(token.text)
                continue
            return None
        if close is None or not words or words == ["struct"]:
            return None
        return words, close

    def primary(self, pos, limit):
        if pos >= limit:
            return None
        token = self.tokens[pos]
        if token.kind == "num":
            value = integer_literal_value(token.text)
            return FoldNode("num", pos, pos + 1, value)
        if token.kind == "id" and token.text not in C_KEYWORDS:
            return FoldNode("name", pos, pos + 1)
        if token.kind in ("str", "chr"):
            return FoldNode("name", pos, pos + 1)
        if token.text == "(":
            inner = self.expression(pos + 1, limit, 0)
            if inner is None or self.text(inner.end, limit) != ")":
                return None
            return FoldNode("paren", pos, inner.end + 1, inner.value,
                            children=(inner,), compound=inner.compound)
        return None

    def postfix(self, node, limit):
        while node is not None:
            text = self.text(node.end, limit)
            if text in ("(", "["):
                close = self.matching(node.end, limit)
                if close is None:
                    return node
                arguments = []
                start = node.end + 1
                while start < close:
                    argument = self.expression(start, close, FOLD_ASSIGNMENT)
                    if argument is None:
                        break
                    arguments.append(argument)
                    if self.text(argument.end, close) != ",":
                        break
                    start = argument.end + 1
                node = FoldNode("call", node.start, close + 1,
                                children=(node,) + tuple(arguments))
            elif text in (".", "->") and node.end + 1 < limit \
                    and self.tokens[node.end + 1].kind == "id":
                node = FoldNode("member", node.start, node.end + 2,
                                children=(node,))
            elif text in ("++", "--"):
                node = FoldNode("update", node.start, node.end + 1,
                                children=(node,))
            else:
                return node
        return node

    def unary(self, pos, limit):
        text = self.text(pos, limit)
        if text is None:
            return None
        if text == "sizeof":
            if self.text(pos + 1, limit) == "(":
                close = self.matching(pos + 1, limit)
                if close is None:
                    return None
                return FoldNode("name", pos, close + 1)
            operand = self.unary(pos + 1, limit)
            return None if operand is None else FoldNode(
                "name", pos, operand.end, children=(operand,))
        if text == "(":
            cast = self.cast_words(pos, limit)
            if cast is not None:
                words, close = cast
                operand = self.unary(close + 1, limit)
                if operand is None:
                    return None
                value = None
                if operand.value is not None and "*" not in words:
                    value = _cast_value(words, operand.value)
                # A cast of one literal is that literal at another width, as
                # a names.h address cast to its word form is; the literal is
                # linted as written and the cast only folds inside a larger
                # constant expression.
                return FoldNode("cast", pos, operand.end, value,
                                children=(operand,),
                                compound=operand.compound)
        if text in ("+", "-", "~", "!", "*", "&", "++", "--"):
            operand = self.unary(pos + 1, limit)
            if operand is None:
                return None
            value = None
            if operand.value is not None:
                value = {"+": operand.value,
                         "-": (-operand.value) & 0xFFFFFFFF,
                         "~": (~operand.value) & 0xFFFFFFFF,
                         "!": int(not operand.value)}.get(text)
            return FoldNode("unary", pos, operand.end, value, op=text,
                            children=(operand,), compound=True)
        return self.postfix(self.primary(pos, limit), limit)

    def expression(self, pos, limit, minimum):
        left = self.unary(pos, limit)
        while left is not None:
            text = self.text(left.end, limit)
            if text in FOLD_ASSIGNMENTS and minimum <= FOLD_ASSIGNMENT:
                right = self.expression(left.end + 1, limit, FOLD_ASSIGNMENT)
                if right is None:
                    return left
                left = FoldNode("assign", left.start, right.end, op=text,
                                children=(left, right))
                continue
            if text == "?" and minimum <= FOLD_CONDITIONAL:
                first = self.expression(left.end + 1, limit, 0)
                if first is None or self.text(first.end, limit) != ":":
                    return left
                second = self.expression(first.end + 1, limit,
                                         FOLD_CONDITIONAL)
                if second is None:
                    return left
                value = None
                if None not in (left.value, first.value, second.value):
                    value = first.value if left.value else second.value
                left = FoldNode("conditional", left.start, second.end, value,
                                children=(left, first, second), compound=True)
                continue
            precedence = FOLD_BINARY.get(text)
            if precedence is None or precedence < minimum:
                return left
            right = self.expression(left.end + 1, limit, precedence + 1)
            if right is None:
                return left
            value = None
            if left.value is not None and right.value is not None:
                value = _fold_apply(text, left.value, right.value)
            left = FoldNode("binary", left.start, right.end, value, op=text,
                            children=(left, right), compound=True)
        return left

    def statements(self):
        found = []
        pos = 0
        count = len(self.tokens)
        while pos < count:
            text = self.tokens[pos].text
            if text in FOLD_CONTROL_HEADS and pos + 1 < count \
                    and self.tokens[pos + 1].text == "(":
                close = self.matching(pos + 1, count)
                if close is not None:
                    start = pos + 2
                    while start < close:
                        node = self.expression(start, close, 0)
                        if node is None:
                            start += 1
                            continue
                        found.append(node)
                        start = node.end
                    pos = close + 1
                    continue
            node = self.expression(pos, count, 0)
            if node is None:
                pos += 1
                continue
            found.append(node)
            pos = node.end
        return found


def _chain_operands(node, family):
    if node.kind == "binary" and (
            node.op == family or (family == "+" and node.op in ("+", "-"))):
        left = _chain_operands(node.children[0], family)
        right = _chain_operands(node.children[1], family)
        if node.op == "-":
            right = [(-sign, operand) for sign, operand in right]
        return left + right
    return [(1, node)]


def fold_records(node, found):
    if node.value is not None:
        if node.compound:
            wide = None
            inner = node
            while inner.kind == "cast":
                inner = inner.children[0]
            if inner is not node:
                wide = inner.value & 0xFFFFFFFF
            found.append((node.start, node.end, node.value, wide))
        return
    family = None
    if node.kind == "binary" and node.op in ("+", "-"):
        family = "+"
    elif node.kind == "binary" and node.op in FOLD_ASSOCIATIVE:
        family = node.op
    if family is None:
        for child in node.children:
            fold_records(child, found)
        return
    operands = _chain_operands(node, family)
    index = 0
    while index < len(operands):
        if operands[index][1].value is None:
            fold_records(operands[index][1], found)
            index += 1
            continue
        last = index
        while last + 1 < len(operands) and \
                operands[last + 1][1].value is not None:
            last += 1
        if last == index:
            fold_records(operands[index][1], found)
        else:
            run = operands[index:last + 1]
            if family == "+":
                value = sum(sign * operand.value for sign, operand in run)
            else:
                value = run[0][1].value
                for _sign, operand in run[1:]:
                    value = _fold_apply(family, value, operand.value)
            found.append((run[0][1].start, run[-1][1].end,
                          value & 0xFFFFFFFF, None))
        index = last + 1


def folded_constants(expanded, copy_path, excluded_calls):
    tokens = preprocessed_code_tokens(expanded, copy_path)
    if not tokens:
        return []
    contexts = clock_accumulator_contexts(tokens)
    exempt = call_argument_indices(tokens, excluded_calls)
    found = []
    for node in FoldParser(tokens).statements():
        fold_records(node, found)
    results = []
    for start, end, value, wide in found:
        if start in exempt:
            continue
        token_list = tuple(tokens[start:end])
        results.append({
            "value": value,
            "wide": wide,
            "line": token_list[0].line,
            "tokens": token_list,
            "d1_context": (start, end) in contexts,
        })
    return results


def costs_only_plus(tokens, costs):
    saw_plus = False
    for token in tokens:
        if token.kind == "num":
            value = integer_literal_value(token.text)
            if value not in costs:
                return False
        elif token.text == "+":
            saw_plus = True
        elif token.text in ("(", ")"):
            continue
        else:
            return False
    return saw_plus


def folded_d2_allowed(value, tokens, written_allowed):
    masks = set()
    operators = set()
    for token in tokens:
        if token.kind == "num":
            literal = integer_literal_value(token.text)
            if literal in (0xFF, 0xFFFF):
                masks.add(literal)
        else:
            operators.add(token.text)
    if "&" not in operators or "-" not in operators or not masks:
        return False
    for mask in masks:
        width = 8 if mask == 0xFF else 16
        for number in written_allowed:
            if value == ((-number) & ((1 << width) - 1)):
                return True
    return False


def predecessors(info):
    result = {addr: [] for addr in info.addresses}
    for source, target in info.edges:
        result[target].append(source)
    return result


# A dbf counter the caller passes runs up to 65536 iterations on a random
# word; generated states keep its low word at or below this, so that a run
# ends in reasonable time. Writer states.txt lines are not capped.
COUNTER_CAP = 0xFF


@functools.cache
def static_facts(fn):
    """What `ristar-dev facts` proves before any state is run."""
    tool = os.path.join(ROOT, "build", "cargo", "release", "ristar-dev")
    answer = subprocess.run([tool, "facts", "%06X" % fn], cwd=ROOT, capture_output=True, text=True)
    if answer.returncode:
        raise VerifyError(answer.stderr)
    return json.loads(answer.stdout)


def sign_extend(value, bits):
    value &= (1 << bits) - 1
    if value & (1 << (bits - 1)):
        value -= 1 << bits
    return value


def constant_pool(info, hand_literals=(), run_seed=0):
    pool = set()

    def around(value):
        for delta in (-1, 0, 1):
            pool.add((value + delta) & 0xFFFFFFFF)
            pool.add((-value + delta) & 0xFFFFFFFF)

    for generic in (0, 1, 2, 3, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000,
                    0xFFFF, 0x10000, 0x7FFFFFFF):
        around(generic)
    for addr in info.addresses:
        insn = info.insns[addr]
        operand = insn.src
        if operand is None or operand.mode != "imm":
            continue
        if insn.op in ("btst", "bset", "bclr", "bchg"):
            bit = operand.value & 31
            mask = 1 << bit
            pool.add(mask)
            pool.add(~mask & 0xFFFFFFFF)
            pool.add((1 << (bit & 7)))
            continue
        bits = {1: 8, 2: 16}.get(insn.size, 32)
        if insn.op == "moveq":
            bits = 8
        raw = operand.value & ((1 << bits) - 1)
        around(raw)
        around(sign_extend(raw, bits))
        if insn.op in ("andi", "ori", "eori", "and", "or", "eor"):
            pool.add(~raw & 0xFFFFFFFF)
    # A random word rarely picks an entry of a jump table, and every entry must be reached.
    for targets in info.computed_targets.values():
        for index in range(4 * len(targets)):
            pool.update((index, 0x80 | index))
    own = set()
    for value in hand_literals:
        for delta in (-1, 0, 1):
            seed_value = (value + delta) & 0xFFFFFFFF
            own.add(seed_value)
            pool.add(seed_value)
    if len(pool) > POOL_CAP:
        own_sorted = sorted(own)
        if len(own_sorted) >= POOL_CAP:
            return own_sorted[:POOL_CAP]
        rest = sorted(pool - own)
        needed = POOL_CAP - len(own_sorted)
        rng = random.Random(_derived_seed(run_seed, "pool"))
        selected = own_sorted + (rng.sample(rest, needed)
                                 if len(rest) > needed else rest)
        return sorted(selected)
    return sorted(pool)


DIRECTED_BUDGET = 16384
DIR_D32, DIR_DW, DIR_DB, DIR_A32, DIR_A_RAM, DIR_A_ROM, DIR_CCR, \
    DIR_RAM8, DIR_RAM16, DIR_RAM32 = range(10)
PURE_WRITE_DST_OPS = frozenset({
    "move", "movea", "moveq", "lea", "pea", "clr", "move_from_sr",
})
MEMORY_READ_MODES = frozenset({
    "ind", "postinc", "predec", "disp", "index", "absw", "absl",
})
RAM_KIND = {1: DIR_RAM8, 2: DIR_RAM16, 4: DIR_RAM32}


def _read_size(insn):
    return insn.size if insn.size in (1, 2, 4) else 2


def original_reads(info):
    reads = []
    pointer_loads = []
    seen = set()
    first_write = {}

    def mark_write(kind, reg, addr):
        key = (kind, reg)
        if key not in first_write:
            first_write[key] = addr

    for addr in info.addresses:
        insn = info.insns[addr]
        dst = insn.dst
        if dst is not None and dst.mode in ("dreg", "areg"):
            mark_write("d" if dst.mode == "dreg" else "a", dst.reg, addr)
        if insn.op == "movem" and not insn.extra.get("to_mem"):
            for register in insn.extra.get("regs", []):
                if register >= 8:
                    mark_write("a", register - 8, addr)
                else:
                    mark_write("d", register, addr)

    def is_input(kind, reg, addr):
        written = first_write.get((kind, reg))
        return written is None or written >= addr

    def add(desc, key):
        if key not in seen:
            seen.add(key)
            reads.append(desc)

    def add_reg(kind, reg, width, addr):
        if kind == "a" and reg == 7:
            return
        if not is_input(kind, reg, addr):
            return
        add(("reg", kind, reg, width), ("reg", kind, reg))

    def add_address_regs(operand, size, addr):
        if operand is None:
            return
        if operand.mode in ("ind", "postinc", "predec", "disp", "index"):
            add_reg("a", operand.reg, 4, addr)
        if operand.mode in ("index",):
            if operand.xareg:
                add_reg("a", operand.xreg, 4, addr)
            else:
                add_reg("d", operand.xreg, 4 if operand.xlong else 2, addr)

    def add_memory(operand, size, addr, pointer_load):
        mode = operand.mode
        if mode in ("disp", "ind", "postinc", "predec"):
            if operand.reg != 7 and not is_input("a", operand.reg, addr):
                return
            desc = ("mem_base", mode, operand.reg, operand.disp, size,
                    -1, False, False)
        elif mode == "index":
            if operand.reg != 7 and not is_input("a", operand.reg, addr):
                return
            if not is_input("a" if operand.xareg else "d", operand.xreg,
                            addr):
                return
            desc = ("mem_base", "index", operand.reg, operand.disp, size,
                    operand.xreg, operand.xareg, operand.xlong)
        elif mode in ("absw", "absl"):
            address_value = operand.value & 0xFFFFFF
            if address_value < RAM_BASE or (
                    HARDWARE_START <= address_value <= HARDWARE_END):
                return
            desc = ("mem_abs", address_value, size)
        else:
            return
        if pointer_load:
            if desc not in pointer_loads:
                pointer_loads.append(desc)
            return
        add(desc, desc)

    def operand_reads(operand, size, addr, memory_reads=True,
                      pointer_load=False, register_reads=True):
        if operand is None:
            return
        add_address_regs(operand, size, addr)
        if operand.mode == "dreg":
            if register_reads:
                add_reg("d", operand.reg, _read_width_for_size(size), addr)
        elif operand.mode == "areg":
            if register_reads:
                add_reg("a", operand.reg, 4, addr)
        elif memory_reads and operand.mode in MEMORY_READ_MODES:
            add_memory(operand, size, addr, pointer_load)

    for addr in info.addresses:
        insn = info.insns[addr]
        size = _read_size(insn)
        src = insn.src
        dst = insn.dst
        if insn.op in ("lea", "pea"):
            operand_reads(src, 4, addr, memory_reads=False)
        elif src is not None:
            pointer_load = dst is not None and dst.mode == "areg"
            operand_reads(src, size, addr, pointer_load=pointer_load)
        if dst is not None:
            dst_reads = insn.op not in PURE_WRITE_DST_OPS
            if insn.op == "dbcc":
                add_reg("d", dst.reg, 2, addr)
            else:
                operand_reads(dst, size, addr, memory_reads=dst_reads,
                              register_reads=dst_reads)
        if insn.op == "movem" and insn.extra.get("to_mem"):
            for register in insn.extra.get("regs", []):
                if register >= 8:
                    add_reg("a", register - 8, size, addr)
                else:
                    add_reg("d", register, size, addr)
    return reads, pointer_loads

def _read_width_for_size(size):
    return size if size in (1, 2, 4) else 2


def read_width_bits(read):
    if read[0] == "reg":
        return read[3] * 8
    if read[0] == "mem_base":
        return read[4] * 8
    return read[2] * 8


def read_value_mask(read):
    return (1 << read_width_bits(read)) - 1


def read_constraints(read, value):
    if read[0] == "reg":
        kind = read[1]
        reg = read[2]
        width = read[3]
        if kind == "d":
            mask, code = {1: (0xFF, DIR_DB), 2: (0xFFFF, DIR_DW),
                          4: (0xFFFFFFFF, DIR_D32)}[width]
            return [(code, reg, value & mask)]
        safe = (value & 0xFFFFFF)
        if value & 1 or not (0xE01000 <= safe <= 0xFFE000):
            return None
        return [(DIR_A32, reg, value & 0xFFFFFFFF)]
    if read[0] == "mem_abs":
        addr = read[1]
        size = read[2]
        offset = addr & 0xFFFF
        return [(RAM_KIND[size], offset, value & ((1 << (8 * size)) - 1))]
    _, mode, base, disp, size, xreg, xareg, xlong = read
    base_offset = 0x1000 + base * 0x1000
    if mode == "predec":
        target = base_offset - size
        base_value = base_offset
    else:
        target = base_offset + disp
        base_value = base_offset
    if target < 0 or target > 0xFFFF or (size > 1 and target & 1):
        return None
    constraints = [(DIR_A_RAM, base, base_value)]
    if mode == "index":
        if xreg == base:
            return None
        constraints.append((DIR_A32 if xareg else DIR_D32, xreg, 0))
    constraints.append((RAM_KIND[size], target & 0xFFFF,
                        value & ((1 << (8 * size)) - 1)))
    return constraints


def _merge_constraint_lists(parts):
    if any(part is None for part in parts):
        return None
    reg_seen = {}
    ram_bytes = {}
    result = []
    for part in parts:
        for kind, reg, value in part:
            if kind in (DIR_D32, DIR_DW, DIR_DB):
                key = ("d", reg)
                normalized = (kind, value & {DIR_D32: 0xFFFFFFFF,
                                            DIR_DW: 0xFFFF,
                                            DIR_DB: 0xFF}[kind])
            elif kind in (DIR_A32, DIR_A_RAM, DIR_A_ROM):
                key = ("a", reg)
                normalized = (kind, value & 0xFFFFFFFF)
            elif kind in (DIR_RAM8, DIR_RAM16, DIR_RAM32):
                size = {DIR_RAM8: 1, DIR_RAM16: 2, DIR_RAM32: 4}[kind]
                conflict = False
                for index in range(size):
                    offset = (reg + index) & 0xFFFF
                    byte = (value >> (8 * (size - 1 - index))) & 0xFF
                    if offset in ram_bytes and ram_bytes[offset] != byte:
                        conflict = True
                        break
                if conflict:
                    return None
                for index in range(size):
                    offset = (reg + index) & 0xFFFF
                    byte = (value >> (8 * (size - 1 - index))) & 0xFF
                    ram_bytes[offset] = byte
                result.append((kind, reg, value))
                continue
            else:
                return None
            if key in reg_seen and reg_seen[key] != normalized:
                return None
            if key in reg_seen:
                continue
            reg_seen[key] = normalized
            result.append((kind, reg, value))
    return result


def _derived_seed(run_seed, label):
    offset = {"pairs": 0, "relations": 1, "pool": 2}[label]
    return (run_seed + offset) & 0xFFFFFFFFFFFFFFFF


def _sample_combinations(total, cap, seed):
    if total <= cap:
        return list(range(total))
    rng = random.Random(seed)
    return sorted(rng.sample(range(total), cap))


def directed_seed_states(info, hand_literals, pool, run_seed=0):
    reads, pointer_loads = original_reads(info)
    fixup = []
    for pointer in pointer_loads:
        size = pointer[-1] if pointer[0] == "mem_base" else pointer[2]
        safe = {1: 0x10, 2: 0xF000, 4: 0xFFFFF000}.get(size, 0xFFFFF000)
        constraints = read_constraints(pointer, safe)
        if constraints:
            fixup.extend(constraints)
    literals = sorted(hand_literals)
    pool_values = sorted(set(pool))
    pair_reads = [(first, second)
                  for first in range(len(reads))
                  for second in range(first + 1, len(reads))]
    pair_possible = len(pair_reads) * len(literals) * len(literals)
    pair_states = []
    pair_indices = []
    if literals and pair_possible:
        pair_indices = _sample_combinations(
            pair_possible, DIRECTED_BUDGET,
            _derived_seed(run_seed, "pairs"))
        for index in pair_indices:
            c2_index = index % len(literals)
            rest = index // len(literals)
            c1_index = rest % len(literals)
            pair_index = rest // len(literals)
            a_index, b_index = pair_reads[pair_index]
            merged = _merge_constraint_lists([
                fixup,
                read_constraints(reads[a_index], literals[c1_index]),
                read_constraints(reads[b_index], literals[c2_index])])
            if merged is not None:
                pair_states.append(merged)
    rel_pairs = [(a, b) for a in range(len(reads))
                 for b in range(len(reads)) if a != b]
    rel_possible = (len(rel_pairs) * len(literals) * len(pool_values) * 3)
    rel_states = []
    rel_indices = []
    if literals and pool_values and rel_possible:
        rel_indices = _sample_combinations(
            rel_possible, DIRECTED_BUDGET,
            _derived_seed(run_seed, "relations"))
        for index in rel_indices:
            op = index % 3
            rest = index // 3
            pool_index = rest % len(pool_values)
            rest //= len(pool_values)
            lit_index = rest % len(literals)
            pair_index = rest // len(literals)
            a_read_index, b_read_index = rel_pairs[pair_index]
            a_read = reads[a_read_index]
            b_read = reads[b_read_index]
            a_value = pool_values[pool_index] & read_value_mask(a_read)
            c_value = literals[lit_index]
            b_mask = read_value_mask(b_read)
            if op == 0:
                b_value = (a_value ^ c_value) & b_mask
            elif op == 1:
                b_value = (a_value + c_value) & b_mask
            else:
                b_value = (a_value - c_value) & b_mask
            merged = _merge_constraint_lists([
                fixup,
                read_constraints(a_read, a_value),
                read_constraints(b_read, b_value)])
            if merged is not None:
                rel_states.append(merged)
    return (pair_states, rel_states,
            (len(pair_indices), pair_possible),
            (len(rel_indices), rel_possible))


FLOW_X, FLOW_N, FLOW_Z, FLOW_V, FLOW_C = 1, 2, 4, 8, 16
FLOW_NZVC = FLOW_N | FLOW_Z | FLOW_V | FLOW_C
FLOW_FLAGS = FLOW_X | FLOW_NZVC
FLOW_ALL_EVENTS = 0xFF
FLOW_ALL_REGS = (1 << 64) - 1
FLOW_CONDITION_FLAGS = {
    "t": 0, "f": 0, "hi": FLOW_C | FLOW_Z, "ls": FLOW_C | FLOW_Z,
    "cc": FLOW_C, "cs": FLOW_C, "ne": FLOW_Z, "eq": FLOW_Z,
    "vc": FLOW_V, "vs": FLOW_V, "pl": FLOW_N, "mi": FLOW_N,
    "ge": FLOW_N | FLOW_V, "lt": FLOW_N | FLOW_V,
    "gt": FLOW_N | FLOW_V | FLOW_Z, "le": FLOW_N | FLOW_V | FLOW_Z,
}
FLOW_SHIFTS = frozenset({"asl", "asr", "lsl", "lsr", "rol", "ror",
                         "roxl", "roxr"})
FLOW_MEMORY_MODES = MEMORY_READ_MODES | {"pcdisp", "pcindex"}


def flow_d(register, size):
    return ((1 << min(size, 4)) - 1) << (4 * register)


def flow_a(register, size=4):
    return ((1 << min(size, 4)) - 1) << (32 + 4 * register)


def flow_index_register(operand):
    width = 4 if operand.xlong else 2
    return (flow_a(operand.xreg, width) if operand.xareg
            else flow_d(operand.xreg, width))


def flow_address_registers(operand):
    if operand is None:
        return 0
    if operand.mode in ("ind", "postinc", "predec", "disp"):
        return flow_a(operand.reg)
    if operand.mode == "index":
        return flow_a(operand.reg) | flow_index_register(operand)
    if operand.mode == "pcindex":
        return flow_index_register(operand)
    return 0


def flow_use(operand, size):
    if operand is None or operand.mode == "imm":
        return 0, False
    if operand.mode == "dreg":
        return flow_d(operand.reg, size), False
    if operand.mode == "areg":
        return flow_a(operand.reg, max(size, 2)), False
    if operand.mode == "pcindex":
        return flow_index_register(operand), True
    return 0, operand.mode in FLOW_MEMORY_MODES


def flow_def(operand, size):
    if operand is None:
        return 0, False
    if operand.mode == "dreg":
        return flow_d(operand.reg, size), False
    if operand.mode == "areg":
        return flow_a(operand.reg), False
    return 0, operand.mode in MEMORY_READ_MODES


def flow_groups(insn):
    op = insn.op
    size = insn.size if insn.size in (1, 2, 4) else 2
    src = insn.src
    dst = insn.dst
    groups = []
    cond_regs = 0
    cond_flags = 0

    def group(def_regs, def_flags, use_regs, use_flags, reads=False,
              writes=False):
        groups.append((def_regs, def_flags, use_regs, use_flags,
                       FLOW_ALL_EVENTS if reads is True else (reads or 0),
                       FLOW_ALL_EVENTS if writes is True else (writes or 0)))

    def updates(*operands):
        for operand in operands:
            if operand is not None and operand.mode in ("postinc", "predec"):
                group(flow_a(operand.reg), 0, flow_a(operand.reg), 0)

    src_regs, src_reads = flow_use(src, size)
    dst_regs, dst_reads = flow_use(dst, size)
    def_regs, def_writes = flow_def(dst, size)
    reads_either = src_reads or dst_reads
    expected_reads = 0
    expected_writes = 0
    if op == "move":
        group(def_regs, 0, src_regs, 0, src_reads, def_writes)
        group(0, FLOW_NZVC, src_regs, 0, src_reads)
        updates(src, dst)
    elif op == "movea":
        group(flow_a(dst.reg), 0, src_regs, 0, src_reads)
        updates(src)
    elif op == "moveq":
        group(flow_d(dst.reg, 4), FLOW_NZVC, 0, 0)
    elif op == "lea":
        group(flow_a(dst.reg), 0, flow_address_registers(src), 0)
    elif op == "pea":
        group(0, 0, flow_address_registers(src), 0, False, True)
        group(flow_a(7), 0, flow_a(7), 0)
    elif op == "clr":
        group(def_regs, FLOW_NZVC, 0, 0, False, def_writes)
        updates(dst)
    elif op in ("add", "sub", "addi", "subi", "addq", "subq", "adda",
                "suba"):
        if op in ("adda", "suba") or dst.mode == "areg":
            group(flow_a(dst.reg), 0, src_regs | flow_a(dst.reg), 0,
                  src_reads)
        else:
            group(def_regs, FLOW_FLAGS, src_regs | dst_regs, 0,
                  reads_either, def_writes)
        updates(src, dst)
    elif op in ("and", "or", "eor", "andi", "ori", "eori"):
        group(def_regs, FLOW_NZVC, src_regs | dst_regs, 0, reads_either,
              def_writes)
        updates(src, dst)
    elif op in ("cmp", "cmpi", "cmpa", "cmpm"):
        if op == "cmpa":
            dst_regs = flow_a(dst.reg)
        group(0, FLOW_NZVC, src_regs | dst_regs, 0, reads_either)
        updates(src, dst)
    elif op == "tst":
        group(0, FLOW_NZVC, dst_regs, 0, dst_reads)
        updates(dst)
    elif op == "btst":
        group(0, FLOW_Z, src_regs | dst_regs, 0, reads_either)
        updates(dst)
    elif op in ("bchg", "bclr", "bset"):
        group(def_regs, 0, src_regs | dst_regs, 0, reads_either, def_writes)
        group(0, FLOW_Z, src_regs | dst_regs, 0, reads_either)
        updates(dst)
    elif op in ("neg", "not"):
        flags = FLOW_FLAGS if op == "neg" else FLOW_NZVC
        group(def_regs, flags, dst_regs, 0, dst_reads, def_writes)
        updates(dst)
    elif op in ("negx", "nbcd"):
        group(def_regs, FLOW_FLAGS, dst_regs, FLOW_X | FLOW_Z, dst_reads,
              def_writes)
        updates(dst)
    elif op in ("addx", "subx", "abcd", "sbcd"):
        group(def_regs, FLOW_FLAGS, src_regs | dst_regs, FLOW_X | FLOW_Z,
              reads_either, def_writes)
        updates(src, dst)
    elif op == "ext":
        group(flow_d(dst.reg, size), FLOW_NZVC, flow_d(dst.reg, size), 0)
    elif op == "swap":
        group(flow_d(dst.reg, 4), FLOW_NZVC, flow_d(dst.reg, 4), 0)
    elif op == "exg":
        first = flow_use(src, 4)[0]
        second = flow_use(dst, 4)[0]
        group(first, 0, second, 0)
        group(second, 0, first, 0)
    elif op in FLOW_SHIFTS:
        rotate_x = FLOW_X if op in ("roxl", "roxr") else 0
        if dst.mode == "dreg":
            count = flow_d(src.reg, 1) if src.mode == "dreg" else 0
            kept = FLOW_X if src.mode == "dreg" else 0
            group(flow_d(dst.reg, size), FLOW_FLAGS,
                  flow_d(dst.reg, size) | count, rotate_x | kept)
        else:
            group(0, FLOW_FLAGS, 0, rotate_x, True, True)
            updates(dst)
    elif op in ("mulu", "muls"):
        group(flow_d(dst.reg, 4), FLOW_NZVC, src_regs | flow_d(dst.reg, 2),
              0, src_reads)
        updates(src)
    elif op in ("divu", "divs"):
        group(flow_d(dst.reg, 4), FLOW_NZVC, src_regs | flow_d(dst.reg, 4),
              0, src_reads)
        cond_regs = src_regs
        updates(src)
    elif op == "scc":
        group(def_regs, 0, 0, FLOW_CONDITION_FLAGS[CC_NAMES[insn.cond]],
              False, def_writes)
        updates(dst)
    elif op == "dbcc":
        group(flow_d(dst.reg, 2), 0, flow_d(dst.reg, 2), 0)
        cond_regs = flow_d(dst.reg, 2)
        cond_flags = FLOW_CONDITION_FLAGS[CC_NAMES[insn.cond]]
    elif op == "bcc":
        cond_flags = FLOW_CONDITION_FLAGS[CC_NAMES[insn.cond]]
    elif op in ("bra", "nop", "rts") or (op == "jmp" and insn.flow == "jump"):
        pass
    elif op == "jmp":
        cond_regs = flow_address_registers(src)
    elif op == "chk":
        both = src_regs | flow_d(dst.reg, 2)
        group(0, FLOW_N, both, FLOW_N, src_reads)
        cond_regs = both
        updates(src)
    elif op == "tas":
        group(def_regs, FLOW_NZVC, dst_regs, 0, dst_reads, def_writes)
        updates(dst)
    elif op == "link":
        group(0, 0, flow_a(src.reg), 0, False, True)
        group(flow_a(src.reg), 0, flow_a(7), 0)
        group(flow_a(7), 0, flow_a(7), 0)
    elif op == "unlk":
        group(flow_a(7), 0, flow_a(src.reg), 0)
        group(flow_a(src.reg), 0, 0, 0, True)
    elif op == "move_to_ccr":
        group(0, FLOW_FLAGS, src_regs, 0, src_reads)
        updates(src)
    elif op in ("andi_ccr", "ori_ccr", "eori_ccr"):
        group(0, FLOW_FLAGS, 0, FLOW_FLAGS)
    elif op == "move_from_sr":
        group(def_regs, 0, 0, FLOW_FLAGS, False, def_writes)
        updates(dst)
    elif op == "move_usp":
        if not insn.extra.get("to_usp"):
            group(flow_a(dst.reg), 0, 0, 0)
    elif op == "movep":
        if insn.extra.get("to_mem"):
            group(0, 0, src_regs, 0, False, True)
        else:
            group(def_regs, 0, 0, 0, True)
    elif op == "movem":
        registers = insn.extra.get("regs", [])
        indexed = len(registers) < FLOW_ALL_EVENTS - 1
        for number, register in enumerate(registers):
            location = (flow_a(register - 8) if register >= 8
                        else flow_d(register, 4))
            event = number + 1 if indexed else True
            if insn.extra.get("to_mem"):
                used = (flow_a(register - 8, size) if register >= 8
                        else flow_d(register, size))
                group(0, 0, used, 0, False, event)
            else:
                group(location, 0, 0, 0, event)
        if indexed:
            if insn.extra.get("to_mem"):
                expected_writes = len(registers)
            else:
                expected_reads = len(registers)
        updates(src, dst)
    else:
        group(FLOW_ALL_REGS, FLOW_FLAGS, FLOW_ALL_REGS, FLOW_FLAGS, True,
              True)
        cond_regs = FLOW_ALL_REGS
        cond_flags = FLOW_FLAGS
    address_regs = flow_address_registers(src) | flow_address_registers(dst)
    return (groups, cond_regs, cond_flags, address_regs, expected_reads,
            expected_writes)


def emit_flow_table(lines, info):
    groups = []
    entries = []
    for addr in info.addresses:
        (insn_groups, cond_regs, cond_flags, address_regs, reads,
         writes) = flow_groups(info.insns[addr])
        entries.append((len(groups), len(insn_groups), cond_regs, cond_flags,
                        address_regs, reads, writes))
        groups.extend(insn_groups)
    lines.append("struct flow_group { uint64_t def_regs, use_regs; "
                 "uint8_t def_flags, use_flags, reads, writes; };")
    lines.append("struct flow_insn { uint64_t cond_regs, address_regs; "
                 "uint16_t first, count; uint8_t cond_flags, reads, "
                 "writes; };")
    lines.append("static const struct flow_group case_flow_groups[%d] = {"
                 % max(1, len(groups)))
    for def_regs, def_flags, use_regs, use_flags, reads, writes in (
            groups or [(0, 0, 0, 0, 0, 0)]):
        lines.append("  { 0x%016Xull, 0x%016Xull, %d, %d, %d, %d }," % (
            def_regs, use_regs, def_flags, use_flags, reads, writes))
    lines.append("};")
    lines.append("static const struct flow_insn case_flow[%d] = {"
                 % max(1, len(entries)))
    for (first, count, cond_regs, cond_flags, address_regs, reads,
         writes) in entries or [(0, 0, 0, 0, 0, 0, 0)]:
        lines.append("  { 0x%016Xull, 0x%016Xull, %d, %d, %d, %d, %d }," % (
            cond_regs, address_regs, first, count, cond_flags, reads,
            writes))
    lines.append("};")
    lines.append("")


def cpu_struct_fields(header_path):
    with open(header_path, "r", encoding="utf-8") as handle:
        text = handle.read()
    match = re.search(r"struct\s+cpu\s*\{(.*?)\};", mask_c(text), re.S)
    if match is None:
        raise VerifyError("cannot find struct cpu in %s" % header_path)
    fields = []
    for declaration in match.group(1).split(";"):
        declaration = declaration.strip()
        if not declaration:
            continue
        parsed = re.fullmatch(r"((?:const\s+|unsigned\s+|signed\s+)*"
                              r"[A-Za-z_]\w*)\s+(.+)", declaration, re.S)
        if parsed is None:
            raise VerifyError("cannot parse struct cpu field %r"
                              % declaration)
        for declarator in parsed.group(2).split(","):
            item = re.fullmatch(r"\s*([A-Za-z_]\w*)\s*(\[\s*\d+\s*\])?\s*",
                                declarator)
            if item is None:
                raise VerifyError("cannot parse struct cpu declarator %r"
                                  % declarator)
            fields.append((item.group(1), item.group(2) is not None))
    return fields


def emit_case_header(path, info, fn, candidate, pool, fields,
                     extra_directed=()):
    lines = [
        "/* generated by tools/verify_leaf.py; do not edit */",
        "#define CASE_ENTRY 0x%06Xu" % fn,
        "void orig_%06X(struct cpu *c);" % fn,
        "void hand_%06X(struct cpu *c);" % fn,
        "",
        "static void call_original(struct cpu *c)",
        "{",
        "  orig_%06X(c);" % fn,
        "}",
        "",
        "#if CASE_COVERAGE_ONLY",
        "static void call_candidate(struct cpu *c) { (void)c; }",
        "#else",
        "static void call_candidate(struct cpu *c)",
        "{",
        "  hand_%06X(c);" % fn,
        "}",
        "#endif",
        "",
        "struct verify_edge { uint32_t from, to; };",
        "struct verify_loop { uint32_t head, back; };",
        "struct cpu_field { const char *name; size_t offset, size, element; };",
        "",
    ]
    lines.append("#define CPU_FIELD_COUNT %d" % len(fields))
    lines.append("static const struct cpu_field cpu_fields[%d] = {"
                 % len(fields))
    for name, is_array in fields:
        element = ("sizeof(((struct cpu *)0)->%s[0])" % name if is_array
                   else "sizeof(((struct cpu *)0)->%s)" % name)
        lines.append("  { \"%s\", offsetof(struct cpu, %s), "
                     "sizeof(((struct cpu *)0)->%s), %s }," % (
                         name, name, name, element))
    lines.append("};")
    lines.append("")
    syncs = sorted(set(candidate.sync) | {fn})
    lines.append("static const uint32_t case_syncs[%d] = {" % len(syncs))
    lines.append("  " + ", ".join("0x%06Xu" % item for item in syncs))
    lines.append("};")
    lines.append("#define CASE_SYNC_COUNT %d" % len(syncs))
    lines.append("")
    lines.append("static const uint32_t case_insns[%d] = {"
                 % len(info.addresses))
    for offset in range(0, len(info.addresses), 8):
        chunk = info.addresses[offset:offset + 8]
        lines.append("  " + ", ".join("0x%06Xu" % item for item in chunk)
                     + ",")
    lines.append("};")
    lines.append("#define CASE_INSN_COUNT %d" % len(info.addresses))
    lines.append("")
    emit_flow_table(lines, info)
    exit_kind_number = {"return": 0, "jump": 1, "fall": 2, "computed": 3}
    lines.append("struct verify_exit { uint32_t site, target; uint8_t kind; };")
    lines.append("static const struct verify_exit case_exits[%d] = {"
                 % max(1, len(info.exits)))
    if info.exits:
        for exit_item in info.exits:
            lines.append("  { 0x%06Xu, 0x%06Xu, %d }," % (
                exit_item["site"], exit_item["target"],
                exit_kind_number[exit_item["kind"]]))
    else:
        lines.append("  { 0u, 0u, 0u },")
    lines.append("};")
    lines.append("#define CASE_EXIT_COUNT %d" % len(info.exits))
    targets = sorted({exit_item["target"] for exit_item in info.exits
                      if exit_item["kind"] in ("jump", "fall")})
    lines.append("static const uint32_t case_exit_targets[%d] = {"
                 % max(1, len(targets)))
    if targets:
        lines.append("  " + ", ".join("0x%06Xu" % item
                                      for item in targets) + ",")
    else:
        lines.append("  0u,")
    lines.append("};")
    lines.append("#define CASE_EXIT_TARGET_COUNT %d" % len(targets))
    lines.append("")
    jump_targets = sorted((site, target)
                          for site, values in sorted(
                              info.computed_targets.items())
                          for target in values)
    lines.append("struct verify_jump_target { uint32_t site, target; };")
    lines.append("static const struct verify_jump_target "
                 "case_jump_targets[%d] = {" % max(1, len(jump_targets)))
    if jump_targets:
        for site, target in jump_targets:
            lines.append("  { 0x%06Xu, 0x%06Xu }," % (site, target))
    else:
        lines.append("  { 0u, 0u },")
    lines.append("};")
    lines.append("#define CASE_JUMP_TARGET_COUNT %d" % len(jump_targets))
    passed_tables = sorted({base for site in info.computed_targets
                            if info.insns[site].src.mode == "index"
                            for base in jump_tables().get(site, ((), ()))[0]})
    lines.append("#define CASE_PASSED_TABLE_COUNT %d" % len(passed_tables))
    lines.append("static const uint32_t case_passed_tables[%d] = { %s };"
                 % (max(1, len(passed_tables)),
                    ", ".join("0x%06Xu" % base for base in passed_tables) or "0"))
    lines.append("")
    lines.append("static const struct verify_edge case_edges[%d] = {"
                 % max(1, len(info.edges)))
    if info.edges:
        for source, target in info.edges:
            lines.append("  { 0x%06Xu, 0x%06Xu }," % (source, target))
    else:
        lines.append("  { 0u, 0u },")
    lines.append("};")
    lines.append("#define CASE_EDGE_COUNT %d" % len(info.edges))
    lines.append("")
    lines.append("static const struct verify_loop case_loops[%d] = {"
                 % max(1, len(info.loops)))
    if info.loops:
        for head, back in info.loops:
            lines.append("  { 0x%06Xu, 0x%06Xu }," % (head, back))
    else:
        lines.append("  { 0u, 0u },")
    lines.append("};")
    lines.append("#define CASE_LOOP_COUNT %d" % len(info.loops))
    facts = static_facts(fn)
    for index, name in enumerate(("zero", "one", "many")):
        flags = ["%d" % counts[index] for counts in facts["impossible_counts"]]
        lines.append("static const uint8_t case_loop_proven_%s[%d] = { %s };"
                     % (name, max(1, len(flags)), ", ".join(flags) or "0"))
    lines.append("")
    lines.append("struct verify_divide { uint32_t site; int8_t source; "
                 "uint8_t proven; };")
    lines.append("#define CASE_DIVIDE_COUNT %d" % len(facts["divides"]))
    lines.append("static const struct verify_divide case_divides[%d] = {"
                 % max(1, len(facts["divides"])))
    for divide in facts["divides"] or [(0, -1, False)]:
        lines.append("  { 0x%06Xu, %d, %d }," % tuple(divide))
    lines.append("};")
    counters = facts["counters"].items()
    lines.append("#define COUNTER_CAP 0x%Xu" % COUNTER_CAP)
    lines.append("struct verify_counter { uint8_t reg; uint8_t values; "
                 "uint8_t above_cap; uint64_t loops; };")
    lines.append("#define CASE_COUNTER_COUNT %d" % len(counters))
    lines.append("static const struct verify_counter case_counters[%d] = {"
                 % max(1, len(counters)))
    for register, (values, loops) in counters:
        lines.append("  { %d, %d, %d, 0x%Xull }," % (
            int(register), len(values),
            max(values, default=0) > COUNTER_CAP, loops))
    if not counters:
        lines.append("  { 0, 0, 0, 0ull },")
    lines.append("};")
    lines.append("static const uint8_t case_edge_dead[%d] = { %s };"
                 % (max(1, len(info.edges)),
                    ", ".join("%d" % (list(edge) in facts["dead_edges"])
                              for edge in info.edges) or "0"))
    lines.append("static const uint8_t case_insn_dead[%d] = { %s };"
                 % (max(1, len(info.addresses)),
                    ", ".join("%d" % (addr in facts["dead_insns"])
                              for addr in info.addresses) or "0"))
    lines.append("")
    lines.append("#define CASE_POOL_COUNT %d" % len(pool))
    lines.append("static const uint32_t case_pool[%d] = {" % max(1, len(pool)))
    for offset in range(0, max(1, len(pool)), 6):
        chunk = pool[offset:offset + 6] or [0]
        lines.append("  " + ", ".join("0x%08Xu" % item for item in chunk)
                     + ",")
    lines.append("};")
    lines.append("")
    lines.append("enum directed_kind {")
    lines.append("  DIR_D32 = 0, DIR_DW, DIR_DB, DIR_A32, DIR_A_RAM, "
                 "DIR_A_ROM,")
    lines.append("  DIR_CCR, DIR_RAM8, DIR_RAM16, DIR_RAM32")
    lines.append("};")
    lines.append("struct directed_constraint { uint8_t kind; uint32_t reg; "
                 "uint32_t value; };")
    lines.append("struct directed_state { uint32_t first, count; };")
    constraints = []
    state_entries = []
    required_counters = [[(1, int(register), value)]
                         for register, (values, _loops) in counters
                         for value in values]
    for state in (list(candidate.directed) + required_counters
                  + list(extra_directed)):
        first = len(constraints)
        constraints.extend(state)
        state_entries.append((first, len(state)))
    lines.append("static const struct directed_constraint "
                 "directed_constraints[%d] = {" % max(1, len(constraints)))
    if constraints:
        for kind, reg, value in constraints:
            lines.append("  { %d, %d, 0x%08Xu }," % (kind, reg, value))
    else:
        lines.append("  { 0, 0, 0u },")
    lines.append("};")
    lines.append("static const struct directed_state directed_states[%d] = {"
                 % max(1, len(state_entries)))
    if state_entries:
        for first, count in state_entries:
            lines.append("  { %d, %d }," % (first, count))
    else:
        lines.append("  { 0, 0 },")
    lines.append("};")
    lines.append("#define DIRECTED_STATE_COUNT %d" % len(state_entries))
    lines.append("#define DIRECTED_WRITER_STATE_COUNT %d"
                 % len(candidate.directed))
    lines.append("#define COUNTER_LINE_COUNT %d" % len(required_counters))
    lines.append("#define DIRECTED_WRITER_LINE_COUNT %d"
                 % candidate.writer_lines)
    lines.append("")
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines))


def emit_original(path, body):
    targets = sorted({
        int(match.group(1), 16)
        for match in re.finditer(r"\bfn_([0-9A-Fa-f]{6})\b", mask_c(body))})
    header = [
        "#include \"m68k.h\"",
        "#include \"bus.h\"",
        "",
        "#undef INSN",
        "void verify_leaf_original_insn(struct cpu *c, uint32_t pc);",
        "void verify_leaf_original_exit(struct cpu *c, uint32_t target);",
        "",
        "/* cycle_end is INT64_MAX for every state, so the sync branch of the",
        "   real INSN is unreachable; keeping it out makes this macro free of",
        "   the return that would break the translated body's control flow. */",
        "#define INSN(pc_, cost_) do { \\",
        "  c->cycles += c->pending; \\",
        "  c->pending = 0; \\",
        "  verify_leaf_original_insn(c, (uint32_t)(pc_)); \\",
        "  c->insn_pc = (uint32_t)(pc_); \\",
        "  c->pending = (cost_); \\",
        "} while (0);",
        "",
    ]
    for target in targets:
        header.extend([
            "void fn_%06X(struct cpu *c)" % target,
            "{",
            "  verify_leaf_original_exit(c, 0x%06Xu);" % target,
            "}",
            "",
        ])
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(header) + "\n")
        handle.write(body)
        handle.write("\n")


SHF_WRITE = 0x1
SHF_MERGE = 0x10
SHF_STRINGS = 0x20
# m68k_divide_by_zero passes the translator's own report to m68k_trap.
DIVIDE_TRAP_STRING = b"division by zero\0"
SHF_TLS = 0x400
SHT_SYMTAB = 2
SHT_RELA = 4
STT_OBJECT = 1
STT_FUNC = 2
STT_SECTION = 3
STT_FILE = 4
STB_LOCAL = 0
SHN_UNDEF = 0
SHN_COMMON = 0xFFF2
R_X86_64_64 = 1
R_X86_64_PC32 = 2


class ElfSection:
    __slots__ = ("index", "name", "type", "flags", "offset", "size", "link",
                 "info", "entsize", "data")


class ElfSymbol:
    __slots__ = ("name", "bind", "type", "shndx", "value", "size")


def read_elf(path):
    with open(path, "rb") as handle:
        data = handle.read()
    if data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        raise VerifyError("%s is not a little-endian ELF64 object" % path)
    shoff, = struct.unpack_from("<Q", data, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", data, 0x3A)
    sections = []
    for index in range(shnum):
        fields = struct.unpack_from("<IIQQQQIIQQ", data,
                                    shoff + index * shentsize)
        section = ElfSection()
        section.index = index
        (name_offset, section.type, section.flags, _addr, section.offset,
         section.size, section.link, section.info, _align,
         section.entsize) = fields
        section.name = name_offset
        section.data = (data[section.offset:section.offset + section.size]
                        if section.type != 8 else b"")
        sections.append(section)
    names = sections[shstrndx].data

    def string(table, offset):
        end = table.find(b"\0", offset)
        return table[offset:end].decode("ascii", "replace")

    for section in sections:
        section.name = string(names, section.name)
    symbols = []
    relocations = {}
    for section in sections:
        if section.type == SHT_SYMTAB:
            strings = sections[section.link].data
            for offset in range(0, len(section.data), 24):
                name, info, _other, shndx, value, size = struct.unpack_from(
                    "<IBBHQQ", section.data, offset)
                symbol = ElfSymbol()
                symbol.name = string(strings, name)
                symbol.bind = info >> 4
                symbol.type = info & 0xF
                symbol.shndx = shndx
                symbol.value = value
                symbol.size = size
                symbols.append(symbol)
        elif section.type == SHT_RELA:
            entries = []
            for offset in range(0, len(section.data), 24):
                where, info, addend = struct.unpack_from("<QQq", section.data,
                                                         offset)
                entries.append((where, info & 0xFFFFFFFF, info >> 32, addend))
            relocations[section.info] = entries
    return sections, symbols, relocations


def jump_table_error(section, sections, symbols, relocations):
    entries = relocations.get(section.index, [])
    if not entries:
        return "has no relocations (constant data)"
    width = section.size // len(entries) if section.size else 0
    if width not in (4, 8) or width * len(entries) != section.size:
        return "is not a table of code addresses"
    kind = R_X86_64_PC32 if width == 4 else R_X86_64_64
    text = next((item.index for item in sections if item.name == ".text"),
                None)
    offsets = sorted(entry[0] for entry in entries)
    if offsets != list(range(0, section.size, width)):
        return "has bytes no relocation covers"
    for _where, rtype, symbol_index, _addend in entries:
        symbol = symbols[symbol_index]
        if rtype != kind or symbol.shndx != text:
            return "has an entry that is not a code address"
    if any(section.data):
        return "carries non-zero bytes"
    return None


def object_errors(path, fn, allowed_undefined, instrumented):
    sections, symbols, relocations = read_elf(path)
    errors = []
    constant_bytes = 0
    if not instrumented:
        for section in sections:
            name = section.name
            if section.flags & (SHF_WRITE | SHF_TLS):
                errors.append("section %s is writable or thread-local data"
                              % name)
                continue
            if name in ("", ".strtab", ".symtab", ".shstrtab", ".text",
                        ".rela.text", ".comment", ".note.GNU-stack",
                        ".llvm_addrsig", ".eh_frame", ".rela.eh_frame",
                        ".rela.rodata"):
                continue
            if name.startswith((".debug_", ".rela.debug_")):
                continue
            match = re.fullmatch(r"\.rodata\.cst(4|8|16|32)", name)
            if match:
                width = int(match.group(1))
                if section.entsize != width or not section.flags & SHF_MERGE:
                    errors.append("section %s is not a mergeable constant "
                                  "pool" % name)
                constant_bytes += section.size
                continue
            if re.fullmatch(r"\.rodata\.str1\.\d+", name):
                if section.flags & (SHF_MERGE | SHF_STRINGS) != \
                        SHF_MERGE | SHF_STRINGS \
                        or section.data != DIVIDE_TRAP_STRING:
                    errors.append("section %s holds strings other than the "
                                  "division-by-zero report" % name)
                continue
            if name == ".rodata":
                problem = jump_table_error(section, sections, symbols,
                                           relocations)
                if problem is not None:
                    errors.append("section .rodata %s; a candidate emits no "
                                  "data other than switch jump tables and "
                                  "compiler constant pools" % problem)
                continue
            errors.append("section %s (data or code the candidate may not "
                          "emit)" % name)
        if constant_bytes > CONSTANT_POOL_CAP:
            errors.append("compiler constant pools hold %d bytes, more than "
                          "the %d-byte cap" % (constant_bytes,
                                               CONSTANT_POOL_CAP))
    by_index = {section.index: section for section in sections}
    hand = "hand_%06X" % fn
    defined_hand = False
    for symbol in symbols[1:]:
        name = symbol.name
        if symbol.shndx == SHN_UNDEF:
            if not name:
                continue
            if name in allowed_undefined:
                continue
            if instrumented and name in SANITIZER_DEFINED:
                continue
            errors.append("references undefined symbol %s" % name)
            continue
        if symbol.shndx == SHN_COMMON:
            if instrumented and name in SANITIZER_DEFINED:
                continue
            errors.append("defines common data %s" % name)
            continue
        section = by_index.get(symbol.shndx)
        section_name = section.name if section is not None else ""
        if symbol.bind != STB_LOCAL:
            if name == hand and symbol.type == STT_FUNC \
                    and (section_name == ".text"
                         or (instrumented
                             and section_name == ".text." + hand)):
                defined_hand = True
                continue
            if instrumented and name in SANITIZER_DEFINED:
                continue
            errors.append("defines global symbol %s" % name)
            continue
        if instrumented:
            continue
        if symbol.type in (STT_SECTION, STT_FILE):
            continue
        if symbol.type == STT_FUNC and section_name == ".text":
            continue
        if symbol.type == STT_OBJECT and name.startswith(".L") \
                and re.fullmatch(r"\.rodata\.str1\.\d+", section_name):
            continue
        if symbol.type == STT_OBJECT:
            errors.append("defines data object %s in %s" % (name,
                                                            section_name))
            continue
        if name.startswith(".L") and (section_name == ".text"
                                      or section_name.startswith(".rodata")):
            continue
        errors.append("defines local symbol %s in %s" % (name, section_name))
    if not defined_hand:
        errors.append("does not define %s in .text" % hand)
    return errors, constant_bytes


def game_cflags():
    try:
        with open(GAME_MK, "r", encoding="utf-8") as handle:
            text = handle.read()
    except OSError as error:
        raise VerifyError("cannot read %s: %s" % (GAME_MK, error))
    match = re.search(r"^GAME_CFLAGS\s*:?=\s*((?:.*\\\n)*.*)$", text, re.M)
    if match is None:
        raise VerifyError("Makefile has no GAME_CFLAGS")
    words = match.group(1).replace("\\\n", " ").split()
    flags = [word for word in words if not word.startswith("-I")]
    if "-O2" not in flags:
        raise VerifyError("GAME_CFLAGS in Makefile has no -O2: %s"
                          % " ".join(words))
    return flags


SANITIZER_FLAGS = ["-O1", "-g", "-fsanitize=undefined,address",
                   "-fno-sanitize-recover=all",
                   "-fsanitize-coverage=trace-pc-guard",
                   "-Wall", "-Wextra", "-Werror"]


def candidate_builds(include_dir):
    game = game_cflags() + ["-Werror", "-I" + include_dir]
    return [
        ("game", game, UNDEFINED_GAME, False),
        ("harness-O2", game + ["-DM68K_BUS_EXTERN"], UNDEFINED_HARNESS,
         False),
        ("harness-sanitizer", SANITIZER_FLAGS
         + ["-DM68K_BUS_EXTERN", "-I" + include_dir], UNDEFINED_SANITIZER,
         True),
    ]


def run_command(command, cwd=ROOT, env=None):
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True,
                            env=env)
    if result.returncode != 0:
        detail = (result.stderr or result.stdout or "").strip()
        if len(detail) > 6000:
            detail = detail[-6000:]
        raise VerifyError("command failed: %s\n%s"
                          % (" ".join(command), detail))
    return result


def compile_object(source, output, flags, includes, standard=True):
    command = ["clang"] + (["-std=c11"] if standard else []) + list(flags) \
        + list(includes) + ["-c", source, "-o", output]
    return run_command(command)


def link_objects(output, objects, flags):
    command = ["clang", *flags, *objects, "-o", output]
    return run_command(command)


def prepare_isolation(work, candidate):
    include_dir = os.path.join(work, "include")
    source_dir = os.path.join(work, "source")
    for path in (include_dir, source_dir):
        shutil.rmtree(path, ignore_errors=True)
        os.makedirs(path)
    for name in PLATFORM_HEADERS:
        shutil.copyfile(os.path.join(PLATFORM, name),
                        os.path.join(include_dir, name))
    shutil.copyfile(NAMES_HEADER, os.path.join(include_dir, "names.h"))
    copy = os.path.join(source_dir, os.path.basename(candidate.source_path))
    with open(copy, "w", encoding="utf-8", newline="") as handle:
        handle.write(candidate.source)
    with open(candidate.source_path, "r", encoding="utf-8") as handle:
        if handle.read() != candidate.source:
            raise VerifyError("%s changed while it was being verified"
                              % candidate.source_path)
    return include_dir, copy


def compiler_env(sanitized):
    env = dict(os.environ)
    if sanitized:
        env["ASAN_OPTIONS"] = "detect_leaks=0:abort_on_error=1"
        env["UBSAN_OPTIONS"] = "halt_on_error=1:print_stacktrace=0"
    return env


def cached_compile(source, dependencies, output, flags, includes):
    digest = hashlib.sha1()
    inputs = list(dependencies) + HEADER_DEPS
    for path in inputs:
        try:
            with open(path, "rb") as handle:
                digest.update(handle.read())
        except OSError as error:
            raise VerifyError("cannot read %s: %s" % (path, error))
    digest.update(" ".join(flags + includes).encode())
    stamp = output + ".stamp"
    if os.path.isfile(output) and os.path.isfile(stamp):
        with open(stamp, "r", encoding="utf-8") as handle:
            if handle.read().strip() == digest.hexdigest():
                return output
    temporary = output + ".%d.tmp" % os.getpid()
    compile_object(source, temporary, flags, includes)
    os.replace(temporary, output)
    with open(stamp, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(digest.hexdigest() + "\n")
    return output


def check_candidate_objects(work, fn, copy, include_dir):
    objects = {}
    lines = []
    for name, flags, undefined, instrumented in candidate_builds(include_dir):
        output = os.path.join(work, "candidate_%s.o" % name)
        try:
            compile_object(copy, output, flags, [], standard=False)
        except VerifyError as error:
            raise VerifyError("the candidate does not compile (%s build):\n%s"
                              % (name, error))
        errors, constant_bytes = object_errors(output, fn, undefined,
                                               instrumented)
        if errors:
            raise VerifyError("%s object: %s" % (name, "; ".join(errors)))
        objects[name] = output
        lines.append("object %s: clean (constant pool bytes %d)"
                     % (name, constant_bytes))
    return objects, lines


def build_harness(work, fn, candidate_object, sanitized):
    suffix = "san" if sanitized else "o2"
    sanitizer = (["-O1", "-fsanitize=undefined,address",
                  "-fno-sanitize-recover=all"] if sanitized else ["-O2"])
    warning = ["-Wall", "-Wextra", "-Werror"]
    cache = os.path.join(work, "cache")
    os.makedirs(cache, exist_ok=True)
    objects = [candidate_object] if candidate_object is not None else []
    original_path = os.path.join(work, "original.c")
    objects.append(cached_compile(
        original_path, [original_path],
        os.path.join(cache, "original_%s.o" % suffix),
        [*sanitizer, "-w", "-DM68K_BUS_EXTERN"],
        ["-I" + PLATFORM, "-I" + work]))
    bus_path = os.path.join(PLATFORM, "bus.c")
    objects.append(cached_compile(
        bus_path, [bus_path], os.path.join(cache, "bus_%s.o" % suffix),
        [*sanitizer, "-w", "-DM68K_BUS_EXTERN"], ["-I" + PLATFORM]))
    harness_path = os.path.join(HERE, "harness.c")
    case_path = os.path.join(work, "case_data.h")
    objects.append(cached_compile(
        harness_path, [harness_path, case_path],
        os.path.join(cache, "harness_%s.o" % suffix),
        [*sanitizer, *warning, "-DM68K_BUS_EXTERN"],
        ["-I" + PLATFORM, "-I" + work]))
    binary = os.path.join(work, "harness_%s" % suffix)
    link_objects(binary, objects, sanitizer)
    return binary


def run_harness(binary, seed, states, directed_variants, min_edge,
                sanitized):
    command = [binary, ROM, str(seed),
               str(states), str(directed_variants), str(min_edge)]
    try:
        result = subprocess.run(command, cwd=ROOT, capture_output=True,
                                text=True, env=compiler_env(sanitized),
                                timeout=1800)
    except subprocess.TimeoutExpired:
        raise VerifyError("harness timed out (the candidate did not "
                          "terminate)")
    output = result.stdout
    if result.stderr:
        output += result.stderr
    marker = None
    for line in output.splitlines():
        if line.startswith("RESULT "):
            marker = line
    if result.returncode != 0 and marker is None:
        detail = output.strip()
        if len(detail) > 6000:
            detail = detail[-6000:]
        raise VerifyError("harness aborted (exit %d)\n%s"
                          % (result.returncode, detail))
    return marker, output


def min_edge_states(states):
    return max(2, states // 1000)


def preprocess(copy, include_dir):
    flags = game_cflags() + ["-I" + include_dir]
    result = run_command(["clang", "-E", *flags, copy])
    return result.stdout


READABILITY_ERRORS = ("R3", "R4", "R10", "R11")
GENERIC_NUMBERS = frozenset({
    0, 1, 2, 3, 4, 7, 8, 15, 16, 24, 31, 32, 0x7F, 0x80, 0xFF, 0x7FFF,
    0x8000, 0xFFFF, 0xFF00, 0xFFFFFF, 0xFFFF0000, 0xFFFFFF00, 0x7FFFFFFF,
    0x80000000, 0xFFFFFFFF,
})
ADDRESS_MASKS = frozenset({0xFFFFFFFF, 0xFFFF0000, 0xFFFFFF00})
R4_DATA_DEFINES = os.path.join(HERE, "r4_data_defines.txt")


def r4_data_defines(fn):
    allowed = set()
    with open(R4_DATA_DEFINES, "r", encoding="utf-8") as handle:
        for number, text in enumerate(handle, 1):
            text = text.split("#", 1)[0].strip()
            if not text:
                continue
            fields = text.split()
            if len(fields) != 3:
                raise VerifyError("%s:%d: expected ADDR NAME VALUE"
                                  % (R4_DATA_DEFINES, number))
            if int(fields[0], 16) == fn:
                allowed.add((fields[1], int(fields[2], 16)))
    return frozenset(allowed)


def looks_like_ram_address(number):
    return RAM_BASE <= number <= 0xFFFFFF or number >= 0xFF000000 | RAM_BASE
NAMES_DEFINE_VALUE_RE = re.compile(
    r"^#define\s+([A-Za-z_]\w*)\s+(0x[0-9A-Fa-f]+|\d+)[uU]?\s*$", re.M)


class NamesView:
    def __init__(self, header_text):
        self.identifiers = frozenset(re.findall(
            r"^(?:#define|static inline \w+)\s+([A-Za-z_]\w*)", header_text,
            re.M)) - {"RISTAR_NAMES_H"}
        self.addresses = {}
        for name, value in NAMES_DEFINE_VALUE_RE.findall(header_text):
            number = int(value, 0)
            if name.endswith(("_size", "_addr")) or number < RAM_BASE:
                continue
            self.addresses.setdefault(number & 0xFFFFFF, name)


def literal_value(tokens):
    texts = [token.text for token in tokens if token.text not in "()"]
    if len(texts) != 1:
        return None
    match = re.fullmatch(r"(0[xX][0-9A-Fa-f]+|\d+)[uUlL]*", texts[0])
    return int(match.group(1), 0) if match else None


def integer_literal_value(text):
    digits = text.rstrip("uUlL")
    try:
        if digits.lower().startswith("0x"):
            value = int(digits[2:], 16)
        elif len(digits) > 1 and digits.startswith("0"):
            value = int(digits, 8)
        else:
            value = int(digits, 10)
    except ValueError:
        return None
    return value & 0xFFFFFFFF


def sign_extend_byte(value):
    value &= 0xFF
    return value | 0xFFFFFF00 if value & 0x80 else value


def sign_extend_word(value):
    value &= 0xFFFF
    return value | 0xFFFF0000 if value & 0x8000 else value


CYCLE_COUNT_CALLS = frozenset({
    "INSN", "SYNC", "CHARGE", "m68k_charge", "m68k_sync_point",
    "m68k_refresh_skip", "m68k_muls_extra_cycles", "m68k_divu_cycles",
    "m68k_divs_cycles",
})


def call_argument_indices(tokens, names):
    indices = set()
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in names:
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        depth = 0
        for end in range(index + 1, len(tokens)):
            text = tokens[end].text
            if text == "(":
                depth += 1
            elif text == ")":
                depth -= 1
                if depth == 0:
                    indices.update(range(index + 2, end))
                    break
    return indices


def translated_number_sets(body, fn):
    tokens = lex_c(body, strict=False)
    literal_values = set()
    cost_values = set()
    ignored = set()
    cost_indices = set()
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in CYCLE_COUNT_CALLS:
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        depth = 0
        comma = None
        close = None
        for end in range(index + 1, len(tokens)):
            text = tokens[end].text
            if text == "(":
                depth += 1
            elif text == ")":
                depth -= 1
                if depth == 0:
                    close = end
                    break
            elif text == "," and depth == 1 and comma is None:
                comma = end
        if close is None:
            continue
        if token.text == "INSN" and comma is not None:
            ignored.update(range(index + 2, comma))
            cost_indices.update(range(comma + 1, close))
        else:
            cost_indices.update(range(index + 2, close))
    for index, token in enumerate(tokens):
        if token.kind != "num":
            continue
        value = integer_literal_value(token.text)
        if value is None or value == (fn & 0xFFFFFF):
            continue
        if index in ignored:
            continue
        if index in cost_indices:
            cost_values.add(value)
        else:
            literal_values.add(value)
    return literal_values, cost_values


def allowed_number_values(translated, costs=frozenset()):
    allowed = set(GENERIC_NUMBERS) | set(costs)
    literals = sorted(translated)
    for value in literals:
        derived = {value, (-value) & 0xFFFFFFFF, value & 0xFF,
                   value & 0xFFFF, value & 0xFFFFFF,
                   sign_extend_byte(value), sign_extend_word(value)}
        allowed |= derived
        allowed |= {(-item) & 0xFFFFFFFF for item in derived}
        for delta in (1, -1):
            neighbor = (value + delta) & 0xFFFFFFFF
            allowed.add(neighbor)
            if value <= 0xFFFF:
                allowed.add(neighbor & 0xFFFF)
            if value <= 0xFF:
                allowed.add(neighbor & 0xFF)
    for first in literals:
        for second in literals:
            difference = (first - second) & 0xFFFFFFFF
            allowed.add(difference)
            allowed.add(difference & 0xFFFF)
    for index, first in enumerate(literals):
        for second in literals[index:]:
            product = first * second
            if product < 0x10000:
                allowed.add(product & 0xFFFFFFFF)
                allowed.add((-product) & 0xFFFFFFFF)
    return allowed

def sync_charge_arguments(tokens):
    exempt = call_argument_indices(tokens, ("SYNC", "CHARGE"))
    positions = {id(token): index for index, token in enumerate(tokens)}
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text != "m68k_jump_to":
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        arguments, _end = call_arguments(tokens, index + 1)
        if len(arguments) != 3:
            continue
        exempt.update(positions[id(item)] for item in arguments[2])
        if literal_value(arguments[1]) is not None:
            exempt.update(positions[id(item)] for item in arguments[1])
    for index, token in enumerate(tokens):
        if token.kind != "id" or token.text not in ALLOWED_DIVIDE_TRAP:
            continue
        if index + 1 >= len(tokens) or tokens[index + 1].text != "(":
            continue
        arguments, _end = call_arguments(tokens, index + 1)
        if len(arguments) == 2 and literal_value(arguments[1]) is not None:
            exempt.update(positions[id(item)] for item in arguments[1])
    return exempt


def is_small_shift_count(tokens, index):
    if index == 0 or tokens[index - 1].text not in ("<<", ">>"):
        return False
    value = integer_literal_value(tokens[index].text)
    return value is not None and value < 32


def call_arguments(tokens, open_index):
    arguments = [[]]
    depth = 0
    for index in range(open_index, len(tokens)):
        text = tokens[index].text
        if text in "([{":
            depth += 1
            if depth == 1:
                continue
        elif text in ")]}":
            depth -= 1
            if depth == 0:
                return arguments, index
        elif text == "," and depth == 1:
            arguments.append([])
            continue
        arguments[-1].append(tokens[index])
    return arguments, len(tokens) - 1


def readability_findings(source, insn_count, names, translated_body, fn,
                         folded=(), data_defines=frozenset()):
    tokens = lex_c(source, strict=False)
    directives = directive_lines(tokens)
    code = [token for token in tokens if token.line not in directives]
    findings = []

    def add(rule, detail):
        kind = "error" if rule in READABILITY_ERRORS else "warning"
        findings.append((rule, kind, detail))

    defines = {}
    for line, items in sorted(directives.items()):
        if len(items) >= 3 and items[1].text == "define":
            defines[items[2].text] = (line, items[3:])

    for name, (line, value) in sorted(defines.items()):
        if name.lower() in names.identifiers:
            add("R3", "line %d: #define %s redefines names.h %s"
                % (line, name, name.lower()))
            continue
        number = literal_value(value)
        if number is None or not looks_like_ram_address(number) or number in ADDRESS_MASKS:
            continue
        if (name, number) in data_defines:
            continue
        known = names.addresses.get(number & 0xFFFFFF)
        if known:
            add("R3", "line %d: #define %s is the RAM address names.h "
                "calls %s" % (line, name, known))
        else:
            add("R4", "line %d: #define %s is a RAM address with no "
                "names.h name; add one to db/names" % (line, name))

    if insn_count > 2:
        exits = sum(1 for token in code
                    if token.text in ("m68k_rts", "m68k_jump_to"))
        syncs = sum(1 for token in code if token.text == "SYNC")
        flag_calls = sum(1 for token in code
                         if token.text.startswith("m68k_flags_"))
        if flag_calls > 2 * (exits + syncs):
            add("R10", "%d m68k_flags_ calls for %d exits and %d SYNC; set "
                "the flags once per exit" % (flag_calls, exits, syncs))

    numbers, costs = translated_number_sets(translated_body, fn)
    allowed = allowed_number_values(numbers, costs)
    exempt = sync_charge_arguments(tokens)
    for index, token in enumerate(tokens):
        if token.kind != "num" or index in exempt:
            continue
        value = integer_literal_value(token.text)
        if value is None or value in allowed or is_small_shift_count(tokens,
                                                                     index):
            continue
        add("R11", "the number %s (line %d) does not appear in the translated "
            "body" % (token.text, token.line))
    written_allowed = set()
    for token in tokens:
        if token.kind != "num":
            continue
        value = integer_literal_value(token.text)
        if value is not None and value in allowed:
            written_allowed.add(value)
    for record in folded:
        value = record["value"]
        if value in allowed:
            continue
        # A cast narrows the value it is given, as `t & 0xFF` narrows a
        # written number: `(uint8_t)~(A | B)` is judged by ~(A | B).
        if record["wide"] is not None and record["wide"] in allowed:
            continue
        if record["d1_context"] and costs_only_plus(record["tokens"], costs):
            continue
        if folded_d2_allowed(value, record["tokens"], written_allowed):
            continue
        add("R11", "the folded value 0x%X (line %d) does not appear in "
            "the translated body" % (value, record["line"]))
    return findings


def static_verification(candidate, info, fn, work):
    include_dir, copy = prepare_isolation(work, candidate)
    try:
        errors = sync_and_register_errors(candidate.source, fn, candidate.sync,
                                          original_registers(info))
        expanded = preprocess(copy, include_dir)
    except LintError as error:
        raise VerifyError("lint: %s" % error)
    except VerifyError as error:
        raise VerifyError("the candidate does not preprocess:\n%s" % error)
    if errors:
        raise VerifyError("lint: " + "; ".join(errors))
    for point in candidate.sync:
        if point not in info.insns:
            errors.append("sync point %06X is not an instruction start"
                          % point)
    missing = cycle_without_sync(info, set(candidate.sync) | {fn})
    if missing is not None:
        errors.append("the control-flow cycle through %06X has no sync point"
                      % missing)
    if fn not in column_map(os.path.join(NAMES_DB, "functions.txt")):
        errors.append("add a name for %06X to db/names/functions.txt" % fn)
    if errors:
        raise VerifyError("; ".join(errors))
    hand_literals = hand_seed_literals(expanded, copy)
    folded_lint = folded_constants(
        expanded, copy, ("SYNC", "CHARGE", "m68k_sync_point", "m68k_charge",
                         "m68k_refresh_skip"))
    folded_seed = folded_constants(
        expanded, copy, ("CHARGE", "m68k_charge", "m68k_refresh_skip"))
    objects, lines = check_candidate_objects(work, fn, copy, include_dir)
    return (objects, lines, include_dir, hand_literals,
            folded_lint, folded_seed)


def verify(fn, states, seed):
    started = time.monotonic()
    work = os.path.join(WORK_ROOT, "%06X" % fn)
    os.makedirs(work, exist_ok=True)
    rom = read_rom()
    record = load_function(fn)
    if record is None:
        raise VerifyError("not a function in the analysis")
    info = FunctionInfo(fn, record, rom)
    if not info.ok:
        raise VerifyError("not eligible: %s" % "; ".join(info.reasons))
    problem = hardware_problem(fn)
    if problem is not None:
        raise VerifyError(problem)
    candidate = load_candidate(fn, len(rom))
    body = find_original(fn, info)
    (objects, _object_lines, include_dir, hand_literals,
     folded_lint, folded_seed) = static_verification(candidate, info, fn, work)
    _translated, translated_costs = translated_number_sets(body, fn)
    seed_literals = set(hand_literals)
    for item in folded_seed:
        if item["d1_context"] and costs_only_plus(item["tokens"],
                                                  translated_costs):
            continue
        seed_literals.add(item["value"])
    with open(os.path.join(include_dir, "names.h"), "r",
              encoding="utf-8") as handle:
        findings = readability_findings(
            candidate.source, len(info.addresses), NamesView(handle.read()),
            body, fn, folded_lint, r4_data_defines(fn))
    unreadable = ["%s: %s" % (rule, detail)
                  for rule, kind, detail in findings if kind == "error"]
    pool = constant_pool(info, seed_literals, seed)
    pair_states, relational_states, _, _ = directed_seed_states(
        info, seed_literals, pool, seed)
    generated_directed = pair_states + relational_states
    unknown_counters = static_facts(fn)["unknown"]
    if unknown_counters:
        raise VerifyError("caller_counter_unknown\n" + "\n".join(unknown_counters))
    variants = DEFAULT_DIRECTED_VARIANTS
    if generated_directed:
        candidate.directed = candidate.directed * variants
        variants = 1
    emit_case_header(
        os.path.join(work, "case_data.h"), info, fn, candidate, pool,
        cpu_struct_fields(os.path.join(include_dir, "m68k.h")),
        generated_directed)
    emit_original(os.path.join(work, "original.c"), body)

    for name, sanitized in (("harness-O2", False), ("harness-sanitizer", True)):
        marker, output = run_harness(
            build_harness(work, fn, objects[name], sanitized), seed, states,
            variants, min_edge_states(states), sanitized)
        if marker is None:
            raise VerifyError("%s produced no result" % name)
        fields = dict(re.findall(r"(\w+)=(\S+)", marker))
        if fields.get("status") != "PASS":
            detail = [line for line in output.splitlines()
                      if not line.startswith("RESULT ")]
            raise VerifyError("\n".join(
                ["%s: %s" % (name, fields.get("reason", "comparison failed"))]
                + detail[:300]))
        if not sanitized:
            first = fields
    if unreadable:
        raise VerifyError("readability:\n" + "\n".join(unreadable))
    return ("PASS: verify %06X states=%s coverage=%s/%s edges=%s/%s "
            "rarest_edge=%s seed=%d %.1fs"
            % (fn, first["valid"], first["insns"], first["insns_total"],
               first["edges"], first["edges_total"], first["rarest_edge"],
               seed, time.monotonic() - started))


@functools.cache
def hardware_table():
    with open(os.path.join(GEN, "hardware.txt"), encoding="utf-8") as handle:
        return {int(entry, 16): verdict for entry, verdict in map(str.split, handle)}


def hardware_problem(fn):
    verdict = hardware_table().get(fn, "unknown")
    if not verdict.startswith("yes"):
        return None
    return ("may access C00000-DFFFFF (%s): the harness has no hardware, so "
            "such a function cannot be checked here" % verdict[len("yes:"):])


def collect_eligible(rom):
    callers = callers_map(FUNCTIONS_JSON)
    rows = []
    total = 0
    eligible_count = 0
    for record in iter_functions(FUNCTIONS_JSON):
        total += 1
        quick = (not record["shared"] and not record["ram"]
                 and not record["writes_sr"] and not record["calls"]
                 and record["hardware"] != "yes" and record["exits"]
                 and all(item["kind"] in ("rts", "tail")
                         or (item["kind"] == "jump"
                             and "target" not in item)
                         for item in record["exits"]))
        if not quick:
            continue
        info = FunctionInfo(record["address"], record, rom)
        if not info.ok:
            continue
        eligible_count += 1
        rows.append((record["address"], info, record))
    rows.sort(key=lambda item: (len(item[1].addresses), len(item[1].loops),
                                item[1].memory_uses, item[2]["bytes"],
                                item[0]))
    return rows, eligible_count, total, callers


def next_functions(limit):
    done = replacements()
    names = column_map(os.path.join(NAMES_DB, "functions.txt"))
    rows, _count, total, _callers = collect_eligible(read_rom())
    rows = [row for row in rows
            if row[0] not in done and hardware_problem(row[0]) is None]
    for entry, info, record in rows[:limit]:
        print("%06X insns=%d bytes=%d loops=%d mem=%d %s"
              % (entry, len(info.addresses), record["bytes"], len(info.loops),
                 info.memory_uses, names.get(entry, "-")))
    print("%d of %d functions are hand-written; %d more can be verified now"
          % (len(done), total, len(rows)))


SHIFT_OPS = frozenset({"asl", "asr", "lsl", "lsr", "rol", "ror", "roxl",
                       "roxr"})


def extra_range(insn, item):
    if not item.get("extra"):
        return 0, 0
    bound = item.get("max_extra") or 0
    if insn.op == "bcc":
        return (-14, 0) if insn.length == 2 else (0, bound)
    if insn.op == "dbcc":
        return -14, bound
    if insn.op == "movem":
        return bound, bound
    if insn.op in SHIFT_OPS and insn.src is not None \
            and insn.src.mode == "imm":
        return bound, bound
    return 0, bound


def emitted_extra_rules(body):
    rules = {}
    blocks = re.split(r"(?m)^\s*L_([0-9A-Fa-f]{6}):", body)
    for index in range(1, len(blocks) - 1, 2):
        lines = [line.strip() for line in blocks[index + 1].splitlines()
                 if "c->pending +=" in line]
        if lines:
            rules[int(blocks[index], 16)] = re.sub(r"\s+", " ", " ".join(lines))
    return rules


def lump_successors(info, addr, sync):
    insn = info.insns[addr]
    candidates = []
    if insn.flow == "next":
        candidates.append(addr + insn.length)
    elif insn.flow == "cond":
        candidates.append(addr + insn.length)
        candidates.append(insn.target & 0xFFFFFF)
    elif insn.flow == "jump":
        candidates.append(insn.target & 0xFFFFFF)
    return [target for target in candidates
            if target in info.insns and target not in sync]


def lump_bounds(info, weights, sync, start):
    color = {start: 1}
    order = []
    stack = [(start, iter(lump_successors(info, start, sync)))]
    while stack:
        addr, successors = stack[-1]
        for successor in successors:
            if color.get(successor) == 1:
                raise VerifyError("the control-flow cycle through %06X has no "
                                  "sync point" % successor)
            if successor not in color:
                color[successor] = 1
                stack.append((successor, iter(
                    lump_successors(info, successor, sync))))
                break
        else:
            color[addr] = 2
            order.append(addr)
            stack.pop()
    best_min = {}
    best_max = {}
    choice = {}
    for addr in order:
        low, high = weights[addr]
        successors = lump_successors(info, addr, sync)
        best_min[addr] = low + (min(best_min[item] for item in successors)
                                if successors else 0)
        best_max[addr] = high + (max(best_max[item] for item in successors)
                                 if successors else 0)
        if successors:
            choice[addr] = max(successors, key=lambda item: best_max[item])
    path = [start]
    while path[-1] in choice:
        path.append(choice[path[-1]])
    return best_min[start], best_max[start], path


def natural_sync_points(info):
    preds = predecessors(info)
    points = {addr for addr in info.addresses if len(preds[addr]) >= 2}
    for addr in info.addresses:
        insn = info.insns[addr]
        if insn.flow in ("cond", "jump"):
            target = insn.target & 0xFFFFFF
            if target in info.insns:
                points.add(target)
        if insn.flow == "cond" and addr + insn.length in info.insns:
            points.add(addr + insn.length)
    points.discard(info.entry)
    return {addr for addr in points if info.insns[addr].flow != "ret"}


def max_lump(info, weights, sync):
    return max(lump_bounds(info, weights, sync, start)[1] for start in sync)


def suggest_sync(info, weights):
    sync = {info.entry} | {head for head, _back in info.loops}
    natural = natural_sync_points(info)
    anywhere = {addr for addr in info.addresses
                if addr != info.entry and info.insns[addr].flow != "ret"}
    while max_lump(info, weights, sync) > LUMP_LIMIT:
        best = None
        for rank, pool in ((0, natural), (1, anywhere - natural)):
            for addr in sorted(pool - sync):
                value = max_lump(info, weights, sync | {addr})
                key = (value > LUMP_LIMIT, rank, value, addr)
                if best is None or key < best[0]:
                    best = (key, addr)
        if best is None:
            return None
        sync.add(best[1])
    required = {info.entry} | {head for head, _back in info.loops}
    removable = sorted(sync - required,
                       key=lambda addr: (addr in natural, -addr))
    for addr in removable:
        if max_lump(info, weights, sync - {addr}) <= LUMP_LIMIT:
            sync.discard(addr)
    return sorted(sync - {info.entry})


def print_lumps(info, weights, sync):
    too_long = 0
    for start in sorted(sync):
        low, high, path = lump_bounds(info, weights, sync, start)
        label = "%06X..%06X" % (start, path[-1])
        print("")
        print("lump %s instructions=%d min=%d max=%d"
              % (label, len(path), low, high))
        if high <= LUMP_LIMIT:
            continue
        too_long += 1
        print("TOO LONG lump %s max=%d limit=%d"
              % (label, high, LUMP_LIMIT))
    return too_long


def lumps(fn):
    work = os.path.join(WORK_ROOT, "%06X" % fn)
    rom = read_rom()
    record = load_function(fn)
    if record is None:
        raise VerifyError("not a function in the analysis")
    info = FunctionInfo(fn, record, rom)
    if not info.ok:
        raise VerifyError("not eligible: %s" % "; ".join(info.reasons))
    sync = {fn}
    listed = replacements().get(fn, [])
    sync.update(listed)
    os.makedirs(work, exist_ok=True)
    body = find_original(fn, info)
    rules = emitted_extra_rules(body)
    names = column_map(os.path.join(NAMES_DB, "functions.txt"))
    print("%06X %s" % (fn, names.get(fn, "-")))
    print("sync=entry %06X%s"
          % (fn, "" if not listed else " plus "
             + ",".join("%06X" % item for item in sorted(listed))))
    print("")
    print("%-6s %-32s %6s %-12s %s"
          % ("ADDR", "instruction", "base", "extra", "rule (emitted body)"))
    weights = {}
    items = info.record["instructions"]
    for index, addr in enumerate(info.addresses):
        insn = info.insns[addr]
        if items[index].get("extra") and items[index].get("max_extra") is None:
            raise VerifyError("instruction %06X has a data-dependent extra "
                              "this tool cannot bound; make it a sync point"
                              % addr)
        low, high = extra_range(insn, items[index])
        weights[addr] = (items[index]["cost"] + low, items[index]["cost"] + high)
        extra = "%+d" % low if low == high else "%+d..%+d" % (low, high)
        print("%06X %-32s %6d %-12s %s"
              % (addr, str(insn), items[index]["cost"], extra,
                 rules.get(addr, "-")))
    natural = natural_sync_points(info)
    suggestion = suggest_sync(info, weights)
    print("")
    print("loop heads (a sync point is required in every cycle): %s"
          % (",".join("%06X" % head for head in sorted(
              {head for head, _back in info.loops})) or "-"))
    print("natural sync points (block starts: branch targets, joins and "
          "the instruction after a conditional branch): %s"
          % (",".join("%06X" % addr for addr in sorted(natural)) or "-"))
    if suggestion is None:
        print("suggest: none found (an instruction alone exceeds the limit)")
    else:
        print("suggest sync=%s" % ",".join("%06X" % addr
                                          for addr in suggestion))
    if not listed and suggestion is not None:
        sync = {fn} | set(suggestion)
        print("lumps below use the suggested set")
    try:
        too_long = print_lumps(info, weights, sync)
    except VerifyError as error:
        print("")
        print("CYCLE %s" % error)
        return 0
    print("")
    if too_long:
        return 0
    print("OK")
    return 0


def changed_functions():
    listing = subprocess.run(
        ["git", "status", "--porcelain", "-uall", "--", HAND_DIR], cwd=ROOT,
        capture_output=True, text=True, check=True).stdout
    return sorted({int(item, 16) for item in
                   re.findall(r"fn_([0-9A-F]{6})\.", listing)})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    verify_parser = sub.add_parser("verify")
    verify_parser.add_argument("fn", nargs="*",
                               help="addresses, or all; default: changed files")
    verify_parser.add_argument("--states", type=int, default=DEFAULT_STATES)
    verify_parser.add_argument("--seed", type=int)
    verify_parser.add_argument("--jobs", type=int, default=4)
    next_parser = sub.add_parser("next")
    next_parser.add_argument("--limit", type=int, default=20)
    sub.add_parser("sync").add_argument("fn")
    args = parser.parse_args()
    if args.command == "next":
        next_functions(args.limit)
        return 0
    if args.command == "sync":
        lumps(address(args.fn))
        return 0
    if args.fn == ["all"]:
        functions = sorted(replacements())
    else:
        functions = [address(item) for item in args.fn] or changed_functions()
    seed = secrets.randbits(63) if args.seed is None else args.seed
    failed = 0
    with concurrent.futures.ProcessPoolExecutor(args.jobs) as pool:
        running = {pool.submit(verify, fn, args.states, seed): fn
                   for fn in functions}
        for done in concurrent.futures.as_completed(running):
            try:
                print(done.result(), flush=True)
            except VerifyError as error:
                failed += 1
                print("FAIL: verify %06X seed=%d %s"
                      % (running[done], seed, error), flush=True)
    print("%s: verify functions=%d failed=%d"
          % ("FAIL" if failed else "PASS", len(functions), failed))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
