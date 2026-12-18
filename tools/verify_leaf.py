#!/usr/bin/env python3
"""verify-leaf: accept a hand-written leaf replacement against its translation.

A leaf replacement is a function that makes no call, jumps to no other entry,
never writes SR and has no absolute operand outside ROM or RAM.  The tool
lints the candidate (raw and preprocessed), compiles it exactly as the game
does into objects whose sections and symbols it checks, builds a private
harness from the translated body and the candidate, runs both on
reproducible generated CPU and RAM states, and compares the whole CPU
structure and all of RAM at every declared sync point and at the return.

    python3 tools/verify_leaf.py verify --fn 0C8A98 [--states N] [--seed N]
    python3 tools/verify_leaf.py verify --fn 0C8A98 --source PATH
        [--meta PATH | --sync A,B] [--states-file PATH]
    python3 tools/verify_leaf.py eligible [--limit N] [--subsystem NAME]
    python3 tools/verify_leaf.py lumps --fn 0C8A98 [--sync A,B]
    python3 tools/verify_leaf.py check
"""

import argparse
import hashlib
import json
import os
import re
import resource
import secrets
import shutil
import struct
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.join(ROOT, "tools")
sys.path.insert(0, TOOLS)

from m68k.decode import decode, format_insn
from m68k.emit import supported
from m68k.families import load_families

load_families()

ROM = os.path.join(ROOT, "rom", "ristar.md")
DB = os.path.join(ROOT, "db")
GEN = os.path.join(ROOT, "build", "gen")
FUNCTIONS_JSON = os.path.join(GEN, "functions.json")
NAMES_DIR = os.path.join(ROOT, "build", "gen")
NAMES_DB = os.path.join(DB, "names")
NAMES_HEADER = os.path.join(NAMES_DIR, "names.h")
WORK_ROOT = os.path.join(ROOT, "build", "work", "verify_leaf")
CANDIDATES = os.path.join(ROOT, "candidates")
TEST_DIR = os.path.join(ROOT, "tests", "verify_leaf")
PLATFORM = os.path.join(ROOT, "src", "platform")
GAME_MK = os.path.join(ROOT, "mk", "game.mk")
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

ALLOWED_INCLUDES = ("m68k.h", "m68k_hand.h", "names.h")
PLATFORM_PREFIXES = ("hw_", "vdp_", "io_", "plat_", "run_", "sched_",
                     "bus_", "trace_", "snapshot_")
ALLOWED_RDWR = frozenset({"rd8", "rd16", "rd32", "wr8", "wr16", "wr32"})
ALLOWED_M68K = frozenset({"m68k_rts", "m68k_get_sr", "m68k_get_ccr",
                          "m68k_refresh_skip"})
ALLOWED_M68K_PREFIXES = ("m68k_flags_", "m68k_cc_")
EXPANDED_ONLY = frozenset({"m68k_sync_point", "m68k_charge"})
CPU_VISIBLE_FIELDS = frozenset({"d", "a", "x", "n", "z", "v", "c"})

COMPILER_RUNTIME = frozenset({"memset", "memcpy", "__stack_chk_fail"})
UNDEFINED_GAME = frozenset({
    "m68k_sync", "rom", "rom_size", "ram", "io_read8", "io_read16",
    "io_write8", "io_write16",
}) | COMPILER_RUNTIME
UNDEFINED_GAME_TRACE = UNDEFINED_GAME | {"m68k_trace"}
UNDEFINED_HARNESS = ALLOWED_RDWR | {"m68k_sync"} | COMPILER_RUNTIME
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

SYNC_RE = re.compile(r"\bSYNC\s*\(\s*([^)]*?)\s*\)")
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


class FunctionInfo:
    __slots__ = (
        "entry", "record", "addresses", "costs", "insns", "edges", "loops",
        "reasons", "ok", "memory_uses", "branch_edges", "branches",
    )

    def __init__(self, entry, record, rom):
        self.entry = entry
        self.record = record
        self.addresses = []
        self.costs = []
        self.insns = {}
        self.edges = []
        self.loops = []
        self.reasons = []
        self.memory_uses = 0
        self.branch_edges = 0
        self.branches = 0
        self.ok = False
        self._build(rom)

    def _build(self, rom):
        record = self.record
        for item in record["instructions"]:
            addr = item["address"]
            try:
                insn = decode(rom, addr)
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
        for exit_item in exits:
            if exit_item["kind"] != "rts":
                self.reasons.append("exit %06X is %s, not rts"
                                    % (exit_item["site"], exit_item["kind"]))
        if record["hardware"] == "yes":
            self.reasons.append("accesses a static hardware address")

        address_set = set(self.addresses)
        edge_pairs = []
        for addr in self.addresses:
            insn = self.insns[addr]
            if not supported(insn):
                self.reasons.append("instruction %06X (%s) is not translated"
                                    % (addr, insn.op))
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
            elif insn.flow == "cond":
                target = addr + insn.length
                if target in address_set:
                    edge_pairs.append((addr, target))
                branch_target = insn.target & 0xFFFFFF
                if branch_target in address_set:
                    edge_pairs.append((addr, branch_target))
                else:
                    self.reasons.append("branch at %06X leaves the function"
                                        % addr)
            elif insn.flow == "jump":
                target = insn.target & 0xFFFFFF
                if target in address_set:
                    edge_pairs.append((addr, target))
                else:
                    self.reasons.append("jump at %06X leaves the function"
                                        % addr)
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
    """A backward branch is a loop only if its target can run back to it; a
    jump down to a shared exit or a tail block is not."""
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


def regenerate_gen(directory):
    import translate as translator
    out = os.path.join(directory, "gen")
    verify_out = os.path.join(directory, "verify")
    for path in (out, verify_out):
        if os.path.isdir(path):
            shutil.rmtree(path)
    os.makedirs(directory, exist_ok=True)
    try:
        translator.translate(ROM, DB, out, replacements_path=None,
                             verify_out=verify_out)
    except Exception as error:
        raise VerifyError("cannot regenerate the translation: %s" % error)
    return out


def private_translation(directory):
    global GEN, FUNCTIONS_JSON
    GEN = regenerate_gen(directory)
    FUNCTIONS_JSON = os.path.join(GEN, "functions.json")


def ensure_translation(directory):
    if not os.path.isfile(FUNCTIONS_JSON):
        private_translation(directory)


def names_database_files():
    try:
        entries = sorted(os.listdir(NAMES_DB))
    except OSError:
        return []
    return [os.path.join(NAMES_DB, name) for name in entries
            if name.endswith(".txt")]


def names_header_stale():
    try:
        header_time = os.path.getmtime(NAMES_HEADER)
    except OSError:
        return True
    for path in names_database_files():
        try:
            if os.path.getmtime(path) > header_time:
                return True
        except OSError:
            continue
    return False


def render_names_header():
    import contextlib
    import io
    import names as names_tool
    namespace = argparse.Namespace(db=NAMES_DB, stdout=True, out=None)
    stream = io.StringIO()
    with contextlib.redirect_stdout(stream):
        status = names_tool.cmd_export_header(namespace)
    if status != 0:
        raise VerifyError("names.py export-header failed")
    return stream.getvalue()


def copy_names_header(destination):
    """Copy build/gen/names.h, or render db/names privately when that file is
    older than the database: a verification never writes the shared build
    (review 0006 MF5).  Returns where the header came from."""
    if not names_header_stale():
        shutil.copyfile(NAMES_HEADER, destination)
        return "build/gen/names.h"
    last = None
    for _attempt in range(4):
        try:
            text = render_names_header()
            with open(destination, "w", encoding="utf-8",
                      newline="\n") as handle:
                handle.write(text)
            return ("rendered from db/names (build/gen/names.h is older than "
                    "the database)")
        except Exception as error:
            last = error
            time.sleep(0.25)
    raise VerifyError("cannot render the names header from db/names: %s"
                      % last)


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
            return body, path
    return None, None



def parse_meta(path):
    values = {}
    try:
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except OSError as error:
        raise VerifyError("cannot read %s: %s" % (path, error))
    for number, line in enumerate(lines, 1):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if "=" not in line:
            raise VerifyError("%s:%d: expected key=value" % (path, number))
        key, value = line.split("=", 1)
        key = key.strip()
        value = value.strip()
        if key in values:
            raise VerifyError("%s:%d: duplicate key %s" % (path, number, key))
        values[key] = value
    for required in ("name", "sync"):
        if required not in values:
            raise VerifyError("%s: missing %s=" % (path, required))
    if not re.fullmatch(r"[a-z][a-z0-9_]*", values["name"]):
        raise VerifyError("%s: name=%r is not a readable identifier"
                          % (path, values["name"]))
    points = []
    if values["sync"]:
        for item in values["sync"].split(","):
            if not item:
                raise VerifyError("%s: empty sync address" % path)
            points.append(address(item.strip()))
    if len(set(points)) != len(points):
        raise VerifyError("%s: duplicate sync address" % path)
    values["sync"] = sorted(points)
    for key in ("loop_zero_impossible", "loop_one_impossible"):
        items = []
        if key in values and values[key]:
            for item in values[key].split(","):
                items.append(address(item.strip()))
        values[key] = sorted(set(items))
    return values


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
            if offset & 1 or offset >= rom_size - 1:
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


def candidate_directory(fn):
    return os.path.join(CANDIDATES, "fn_%06X" % fn)


class Candidate:
    __slots__ = (
        "source_path", "source", "meta_path", "states_path", "name", "sync",
        "loop_zero_impossible", "loop_one_impossible", "directed",
        "origin",
    )


def sha256_text(text):
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def sync_list(text):
    points = []
    for item in (text or "").split(","):
        item = item.strip()
        if item:
            points.append(address(item))
    if len(set(points)) != len(points):
        raise VerifyError("duplicate sync address in %r" % text)
    return sorted(points)


def load_candidate(fn, rom_size, directory=None, source=None, meta=None,
                   states=None, sync=None):
    candidate = Candidate()
    if source is None:
        directory = directory or candidate_directory(fn)
        try:
            entries = sorted(os.listdir(directory))
        except OSError as error:
            raise VerifyError("cannot read candidate directory %s: %s"
                              % (directory, error))
        expected = "fn_%06X.c" % fn
        extra = [name for name in entries
                 if name.endswith((".c", ".h", ".inc", ".def"))
                 and name != expected]
        if extra:
            raise VerifyError("candidate directory has extra source or "
                              "header file(s): %s; the game build would "
                              "include a header next to the source before "
                              "src/platform" % ", ".join(extra))
        source = os.path.join(directory, expected)
        meta = meta or os.path.join(directory, "meta.txt")
        states = states or os.path.join(directory, "states.txt")
        candidate.origin = "directory"
    else:
        source = os.path.abspath(source)
        sibling = os.path.dirname(source)
        shadowing = [name for name in PLATFORM_HEADERS + ("names.h",)
                     if os.path.exists(os.path.join(sibling, name))]
        if shadowing:
            raise VerifyError("%s has %s next to it; the game build would "
                              "include that file instead of the platform "
                              "header" % (source, ", ".join(shadowing)))
        default_dir = candidate_directory(fn)
        if meta is None and sync is None:
            path = os.path.join(default_dir, "meta.txt")
            meta = path if os.path.isfile(path) else None
        if states is None:
            path = os.path.join(default_dir, "states.txt")
            states = path if os.path.isfile(path) else None
        candidate.origin = "source"
    try:
        with open(source, "r", encoding="utf-8") as handle:
            candidate.source = handle.read()
    except (OSError, UnicodeDecodeError) as error:
        raise VerifyError("cannot read %s: %s" % (source, error))
    candidate.source_path = source
    candidate.meta_path = meta
    candidate.states_path = states
    candidate.name = None
    candidate.loop_zero_impossible = []
    candidate.loop_one_impossible = []
    if meta is not None:
        values = parse_meta(meta)
        candidate.name = values["name"]
        candidate.sync = values["sync"]
        candidate.loop_zero_impossible = values["loop_zero_impossible"]
        candidate.loop_one_impossible = values["loop_one_impossible"]
    elif sync is None:
        raise VerifyError("no meta.txt and no --sync for %s" % source)
    if sync is not None:
        candidate.sync = sync_list(sync)
    if fn in candidate.sync:
        raise VerifyError("the sync list names the entry %06X; the entry is "
                          "always a sync point" % fn)
    candidate.directed = (parse_states(states, rom_size)
                          if states is not None else [])
    return candidate


def check_meta_name(candidate, fn):
    if candidate.name is None:
        return None
    names = column_map(os.path.join(NAMES_DB, "functions.txt"))
    registered = names.get(fn)
    if registered is None:
        return ("meta.txt name=%s is not in the names database; add it with "
                "./dev -- python3 tools/names.py add-func %06X %s --evidence "
                "\"...\"" % (candidate.name, fn, candidate.name))
    if registered != candidate.name:
        return ("meta.txt name=%s but the names database calls %06X %s; use "
                "the database name or rename it there with evidence"
                % (candidate.name, fn, registered))
    return None


C_KEYWORDS = frozenset((
    "auto break case char const continue default do double else enum extern "
    "float for goto if inline int long register restrict return short signed "
    "sizeof static struct switch typedef union unsigned void volatile while "
    "_Bool asm typeof typeof_unqual"
).split())
CONTROL_WORDS = frozenset({"if", "while", "for", "switch", "return",
                           "sizeof", "do", "else", "case", "goto"})
FORBIDDEN_WORDS = {
    "asm": "inline assembly",
    "extern": "an extern declaration",
    "volatile": "a volatile object",
    "register": "a register variable",
    "typeof": "typeof",
    "typeof_unqual": "typeof",
    "union": "a union (a second view of memory)",
    "float": "floating point",
    "double": "floating point",
}
ALLOWED_RESERVED = frozenset({"_Bool"})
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


class HeaderInfo:
    __slots__ = ("denied", "names_helpers", "header_macros")


def header_declarations(text):
    tokens = lex_c(text, strict=False)
    declared = set()
    macros = set()
    depth = 0
    paren = 0
    previous = None
    line_tokens = {}
    for token in tokens:
        line_tokens.setdefault(token.line, []).append(token)
    directive_lines = set()
    for line, items in line_tokens.items():
        if items[0].first and items[0].text == "#":
            directive_lines.add(line)
            if len(items) >= 3 and items[1].text == "define":
                macros.add(items[2].text)
    statement = []
    for token in tokens:
        if token.line in directive_lines:
            continue
        text = token.text
        if text == "{":
            if depth == 0 and statement and statement[0].text in ("struct",
                                                                   "union",
                                                                   "enum"):
                if len(statement) >= 2 and statement[1].kind == "id":
                    declared.add(statement[1].text)
            depth += 1
        elif text == "}":
            depth -= 1
        elif text == "(":
            if depth == 0 and paren == 0 and previous is not None \
                    and previous.kind == "id" \
                    and previous.text not in C_KEYWORDS:
                declared.add(previous.text)
            paren += 1
        elif text == ")":
            paren -= 1
        elif text in (";", "[", "=") and depth == 0 and paren == 0:
            if previous is not None and previous.kind == "id" \
                    and previous.text not in C_KEYWORDS:
                declared.add(previous.text)
        if depth == 0:
            statement = [] if text in (";", "}") else statement + [token]
        previous = token
    return declared, macros


def names_header_info(include_dir):
    path = os.path.join(include_dir, "names.h")
    with open(path, "r", encoding="utf-8") as handle:
        text = handle.read()
    helpers = frozenset(re.findall(
        r"\bstatic\s+inline\s+[A-Za-z_]\w*\s+([A-Za-z_]\w*)\s*\(", text))
    function_macros = frozenset(re.findall(
        r"^#define\s+([A-Za-z_]\w*)\s+fn_[0-9A-F]{6}\s*$", text, re.M))
    macros = frozenset(re.findall(r"^#define\s+([A-Za-z_]\w*)", text, re.M))
    return helpers, function_macros, macros


def load_header_info(include_dir):
    denied = set()
    macros = set()
    for name in PLATFORM_HEADERS:
        with open(os.path.join(include_dir, name), "r",
                  encoding="utf-8") as handle:
            declared, defined = header_declarations(handle.read())
        denied |= declared
        denied |= defined
        macros |= defined
    helpers, function_macros, names_macros = names_header_info(include_dir)
    denied |= function_macros
    denied.add("RISTAR_NAMES_H")
    denied -= ALLOWED_RDWR
    denied -= ALLOWED_M68K
    denied -= {"SYNC", "CHARGE", "cpu"}
    denied = {name for name in denied
              if not name.startswith(ALLOWED_M68K_PREFIXES)}
    info = HeaderInfo()
    info.denied = frozenset(denied)
    info.names_helpers = helpers
    info.header_macros = frozenset(macros | names_macros)
    return info


def matching_token(tokens, index):
    opening = tokens[index].text
    closing = {"(": ")", "[": "]", "{": "}"}[opening]
    depth = 0
    for position in range(index, len(tokens)):
        text = tokens[position].text
        if text == opening:
            depth += 1
        elif text == closing:
            depth -= 1
            if depth == 0:
                return position
    raise LintError("line %d: unbalanced %r" % (tokens[index].line, opening))


class Item:
    __slots__ = ("kind", "start", "body_start", "end", "name", "is_static")


def declarator_name(tokens, start, end):
    paren = 0
    for position in range(start, end):
        token = tokens[position]
        if token.text == "(":
            if paren == 0 and position > start \
                    and tokens[position - 1].kind == "id" \
                    and tokens[position - 1].text not in C_KEYWORDS:
                close = matching_token(tokens, position)
                return tokens[position - 1].text, position - 1, close
            paren += 1
        elif token.text == ")":
            paren -= 1
    return None, None, None


def split_items(tokens):
    items = []
    start = 0
    index = 0
    while index < len(tokens):
        text = tokens[index].text
        if text in ("(", "["):
            index = matching_token(tokens, index) + 1
            continue
        if text == "{":
            close = matching_token(tokens, index)
            name, _name_at, paren_close = declarator_name(tokens, start, index)
            if name is not None and paren_close == index - 1:
                item = Item()
                item.kind = "function"
                item.start = start
                item.body_start = index
                item.end = close
                item.name = name
                item.is_static = any(tokens[p].text == "static"
                                     for p in range(start, index))
                items.append(item)
                index = close + 1
                start = index
                continue
            index = close + 1
            continue
        if text == ";":
            item = Item()
            item.kind = "declaration"
            item.start = start
            item.body_start = None
            item.end = index
            item.name, _name_at, _close = declarator_name(tokens, start, index)
            item.is_static = any(tokens[p].text == "static"
                                 for p in range(start, index))
            items.append(item)
            index += 1
            start = index
            continue
        index += 1
    if start < len(tokens):
        raise LintError("line %d: declaration without ';' at the end of the "
                        "file" % tokens[start].line)
    return items


def operand_end(token):
    if token.kind in ("num",):
        return True
    if token.kind == "id":
        return token.text not in C_KEYWORDS
    return token.text in (")", "]")


TYPE_WORDS = frozenset({"unsigned", "signed", "int", "char", "short", "long",
                        "const", "_Bool", "void", "struct", "enum"})


def is_cast_close(tokens, index):
    if tokens[index].text != ")":
        return False
    depth = 0
    for position in range(index, -1, -1):
        text = tokens[position].text
        if text == ")":
            depth += 1
        elif text == "(":
            depth -= 1
            if depth == 0:
                break
    else:
        return False
    inside = tokens[position + 1:index]
    if not inside:
        return False
    before = tokens[position - 1] if position > 0 else None
    if before is not None and before.text == ")" \
            and not is_cast_close(tokens, position - 1):
        return False
    if before is not None and (before.kind == "id"
                               and before.text not in C_KEYWORDS
                               or before.text in ("sizeof", "]")):
        return False
    return all(item.text in TYPE_WORDS or item.text == "*"
               or (item.kind == "id" and item.text.endswith("_t"))
               for item in inside)


def declared_without_initializer(tokens, item, name):
    for position in range(item.body_start + 1, item.end):
        token = tokens[position]
        if token.text != name or position + 1 >= item.end:
            continue
        before = tokens[position - 1]
        if tokens[position + 1].text in (";", ",") and (
                before.text in TYPE_WORDS or before.text == "*"
                or (before.kind == "id" and before.text.endswith("_t"))):
            return True
    return False


def enclosing_callee(tokens, index):
    depth = 0
    for position in range(index - 1, -1, -1):
        text = tokens[position].text
        if text in (")", "]", "}"):
            depth += 1
        elif text in ("(", "[", "{"):
            if depth == 0:
                if text != "(" or position == 0:
                    return None
                previous = tokens[position - 1]
                return previous.text if previous.kind == "id" else None
            depth -= 1
    return None


def allowed_call(name, expanded, defined, headers):
    if name in defined:
        return True
    if name in ALLOWED_RDWR or name in ALLOWED_M68K:
        return True
    if name.startswith(ALLOWED_M68K_PREFIXES):
        return True
    if name in headers.names_helpers:
        return True
    if expanded:
        return name in EXPANDED_ONLY
    return name in ("SYNC", "CHARGE")


def cpu_argument_call(name, expanded, defined):
    if name in defined or name in ALLOWED_M68K:
        return True
    if name.startswith(ALLOWED_M68K_PREFIXES):
        return True
    return expanded and name in EXPANDED_ONLY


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


def register_index_errors(tokens, registers, error):
    for position, token in enumerate(tokens):
        if token.text != "[" or position < 2 \
                or tokens[position - 1].text not in ("d", "a") \
                or tokens[position - 2].text != "->":
            continue
        kind = tokens[position - 1].text
        literal = tokens[position + 1] if position + 1 < len(tokens) else None
        closing = tokens[position + 2] if position + 2 < len(tokens) else None
        index = None
        if literal is not None and literal.kind == "num" \
                and closing is not None and closing.text == "]":
            try:
                index = int(literal.text.rstrip("uUlL"), 0)
            except ValueError:
                index = None
        if index is None or not 0 <= index <= 7:
            error(token, "c->%s[] needs a literal index 0-7" % kind)
            continue
        if (kind, index) not in registers:
            error(token, "uses %s%d, a register the original never reads or "
                  "writes (its value in the game is not what the harness "
                  "generates)" % (kind, index))


def lint_tokens(tokens, fn, headers, expanded, fragment=False,
                registers=None):
    errors = []
    where = "after preprocessing, " if expanded else ""

    def error(token, message):
        errors.append("%sline %d: %s" % (where, token.line, message))

    items = [] if fragment else split_items(tokens)
    hand_name = "hand_%06X" % fn
    defined = set()
    owner = [None] * len(tokens)
    for item in items:
        if item.kind == "function":
            defined.add(item.name)
            for position in range(item.body_start, item.end + 1):
                owner[position] = item
        elif item.name is not None:
            defined.add(item.name)

    hand_items = [item for item in items
                  if item.kind == "function" and item.name == hand_name]
    if len(hand_items) != 1 and not fragment:
        errors.append("%sexpected exactly one definition of void %s(struct "
                      "cpu *c)" % (where, hand_name))
    for item in items:
        first = tokens[item.start]
        if item.kind == "function":
            if item.name == hand_name:
                header = [tokens[p].text for p in range(item.start,
                                                        item.body_start)]
                if header != ["void", hand_name, "(", "struct", "cpu", "*",
                              "c", ")"]:
                    error(first, "the replacement must be defined as "
                          "void %s(struct cpu *c) with external linkage"
                          % hand_name)
            elif not item.is_static:
                error(first, "function %s must be static" % item.name)
            continue
        texts = [tokens[p].text for p in range(item.start, item.end)]
        if not texts:
            error(first, "empty declaration")
            continue
        if texts[0] == "typedef":
            if "(" in texts:
                error(first, "a typedef with parentheses (function or "
                      "function-pointer type)")
            continue
        if texts[0] in ("struct", "union", "enum") and texts[-1] == "}":
            continue
        if item.name is not None and item.is_static \
                and tokens[item.end - 1].text == ")":
            if item.name == hand_name:
                error(first, "%s must not be declared static" % hand_name)
            continue
        error(first, "file-scope declaration (an object, a table or a "
              "non-static prototype); read data from ROM or RAM at run time")

    for position, token in enumerate(tokens):
        text = token.text
        item = owner[position]
        previous = tokens[position - 1] if position > 0 else None
        following = tokens[position + 1] if position + 1 < len(tokens) \
            else None
        if token.kind == "str":
            error(token, "string literal (a candidate carries no data; "
                  "AGENTS.md rule 1)")
            continue
        if token.kind == "chr":
            error(token, "character literal")
            continue
        if token.kind == "num":
            problem = literal_problem(text)
            if problem is not None:
                error(token, problem)
            continue
        if token.kind == "id":
            if (text.startswith("__") or re.match(r"_[A-Z]", text)) \
                    and text not in ALLOWED_RESERVED:
                error(token, "reserved identifier %s (builtins, attributes, "
                      "compiler and runtime names are not allowed)" % text)
                continue
            if text in FORBIDDEN_WORDS:
                error(token, "%s (%s)" % (text, FORBIDDEN_WORDS[text]))
                continue
            if text == "static" and item is not None:
                error(token, "static local (mutable or constant data inside "
                      "the function)")
                continue
            if re.fullmatch(r"(?:fn|orig|hand)_[0-9A-Fa-f]{6}", text) \
                    and text != hand_name:
                error(token, "names the translated or another replacement "
                      "function %s" % text)
                continue
            if text.startswith(("verify_leaf_", "g_")) and text not in defined:
                error(token, "uses harness identifier %s" % text)
                continue
            if text in headers.denied and not (expanded
                                               and text in EXPANDED_ONLY):
                error(token, "uses %s, which the platform headers or names.h "
                      "define but a leaf replacement may not use" % text)
                continue
            if not expanded and text in EXPANDED_ONLY:
                error(token, "uses %s; write SYNC or CHARGE" % text)
                continue
            is_call = following is not None and following.text == "("
            if text in defined and not is_call:
                error(token, "uses the function %s as a value" % text)
                continue
            if text == hand_name and is_call and item is not None:
                error(token, "%s calls itself" % hand_name)
                continue
            if (text in ALLOWED_RDWR or text in ALLOWED_M68K
                    or text.startswith(ALLOWED_M68K_PREFIXES)
                    or text in headers.names_helpers
                    or (expanded and text in EXPANDED_ONLY)) and not is_call:
                error(token, "uses the helper %s as a value" % text)
                continue
            if is_call and text not in C_KEYWORDS and item is not None:
                if not allowed_call(text, expanded, defined, headers):
                    error(token, "calls %s, which is not a leaf helper, a "
                          "names.h accessor or a static function of the "
                          "candidate" % text)
                    continue
            if text == "struct" and (following is None
                                     or following.text != "cpu"):
                error(token, "a struct type other than struct cpu (a "
                      "replacement keeps its state in registers, RAM and "
                      "scalar locals)")
                continue
            if text == "struct" and following is not None \
                    and following.text == "cpu":
                ok = (position + 4 < len(tokens)
                      and tokens[position + 2].text == "*"
                      and tokens[position + 3].text == "c"
                      and tokens[position + 4].text in (")", ","))
                before = position - 1
                if before >= 0 and tokens[before].text == "const":
                    before -= 1
                ok = ok and before >= 0 and tokens[before].text in ("(", ",")
                if not ok:
                    error(token, "struct cpu may appear only as the "
                          "parameter 'struct cpu *c'")
                continue
            if text == "c" and not (previous is not None
                                    and previous.text in (".", "->")):
                if previous is not None and previous.text == "*" \
                        and position >= 3 \
                        and tokens[position - 2].text == "cpu" \
                        and tokens[position - 3].text == "struct":
                    continue
                if following is not None and following.text == "->":
                    if previous is not None and previous.text == "&" \
                            and (position < 2
                                 or not operand_end(tokens[position - 2])):
                        error(token, "takes the address of a cpu field")
                    continue
                if previous is not None and previous.text in ("(", ",") \
                        and following is not None \
                        and following.text in (")", ","):
                    callee = enclosing_callee(tokens, position)
                    if callee is not None and cpu_argument_call(
                            callee, expanded, defined):
                        continue
                    error(token, "passes c to %s" % (callee or
                                                    "something other than "
                                                    "a helper"))
                    continue
                error(token, "uses c other than as c->d[], c->a[], a flag "
                      "field or the argument of a helper")
                continue
            continue
        if text == "->":
            if previous is None or previous.text != "c":
                error(token, "-> on something other than c")
                continue
            if following is None or following.text not in CPU_VISIBLE_FIELDS:
                error(token, "accesses c->%s; only d, a, x, n, z, v and c "
                      "are visible to a replacement"
                      % (following.text if following else ""))
                continue
            if following.text in ("d", "a") and (
                    position + 2 >= len(tokens)
                    or tokens[position + 2].text != "["):
                error(token, "c->%s must be indexed directly"
                      % following.text)
            continue
        if text == ")" and is_cast_close(tokens, position):
            close = position
            start = close
            while tokens[start].text != "(" or matching_token(
                    tokens, start) != close:
                start -= 1
            if any(tokens[p].text == "*" for p in range(start, close)):
                error(token, "a cast to a pointer type")
            continue
        if text in ("&", "&&") and (previous is None
                                    or not operand_end(previous)
                                    or is_cast_close(tokens, position - 1)):
            if text == "&&":
                error(token, "address of a label")
                continue
            if following is None or following.kind != "id" \
                    or following.text == "c" \
                    or (position + 2 < len(tokens)
                        and tokens[position + 2].text in ("->", "(")):
                error(token, "takes an address other than of a local "
                      "variable")
                continue
            after = tokens[position + 2] if position + 2 < len(tokens) \
                else None
            callee = enclosing_callee(tokens, position)
            if previous is None or previous.text not in ("(", ",") \
                    or after is None or after.text not in (")", ",") \
                    or callee is None or callee not in defined:
                error(token, "takes the address of %s other than as a whole "
                      "argument of a static function of the candidate (an "
                      "out-parameter)" % following.text)
            elif item is not None and declared_without_initializer(
                    tokens, item, following.text):
                error(token, "takes the address of %s, which is declared "
                      "without an initializer (a helper that does not write "
                      "it would leave stack garbage)" % following.text)
            continue
        if text in ("#", "##"):
            error(token, "stray %s" % text)
            continue
        if text == "[" and following is not None and following.text == "[":
            error(token, "attribute syntax [[...]]")
            continue
        if text == "[" and not (
                previous is not None and previous.text in ("d", "a")
                and position >= 2 and tokens[position - 2].text == "->"):
            error(token, "a subscript other than c->d[] or c->a[] (a local "
                  "array is a table; read tables from ROM or RAM)")
            continue
        if text == "(" and following is not None and following.text == "*":
            close = position + 2
            if close < len(tokens) and tokens[close].kind == "id":
                close += 1
            if close + 1 < len(tokens) and tokens[close].text == ")" \
                    and tokens[close + 1].text == "(":
                error(token, "function pointer declarator")
            continue
        if text == "goto" and following is not None and following.text == "*":
            error(token, "computed goto")
            continue
        if text == "{":
            close = matching_token(tokens, position)
            numbers = sum(1 for p in range(position, close)
                          if tokens[p].kind == "num")
            statements = any(tokens[p].text == ";"
                             for p in range(position + 1, close))
            enum_body = (position >= 1 and tokens[position - 1].text == "enum"
                         or position >= 2
                         and tokens[position - 2].text == "enum")
            if not statements and not enum_body and numbers > 4:
                error(token, "initializer list with %d numbers (a copied "
                      "table?); read tables from ROM or RAM at run time"
                      % numbers)
            continue

    if registers is not None:
        register_index_errors(tokens, registers, error)

    for position, token in enumerate(tokens):
        item = owner[position]
        text = token.text
        sync_word = "m68k_sync_point" if expanded else "SYNC"
        charge_word = "m68k_charge" if expanded else "CHARGE"
        if text in (sync_word, "m68k_rts"):
            if item is None or item.name != hand_name:
                error(token, "%s appears outside the body of %s"
                      % (text, hand_name))
        elif text == charge_word and item is None:
            error(token, "%s appears outside a function body" % text)
    return errors


def literal_problem(text):
    lowered = text.lower()
    if lowered.startswith(("0x", "0b")):
        digits = lowered.rstrip("ul")
        if "." in digits or "p" in digits:
            return "floating literal %s" % text
        try:
            value = int(digits, 0)
        except ValueError:
            return "malformed literal %s" % text
    else:
        digits = lowered.rstrip("ul")
        if not digits.isdigit():
            return "floating or malformed literal %s" % text
        if len(digits) > 1 and digits.startswith("0"):
            return "octal literal %s (write hexadecimal)" % text
        value = int(digits, 10)
    if value > 0xFFFFFFFF:
        return ("literal %s is wider than 32 bits (wider than any 68000 "
                "immediate; a packed table?)" % text)
    return None


def directive_lines(tokens):
    lines = {}
    for token in tokens:
        lines.setdefault(token.line, []).append(token)
    return {line: items for line, items in lines.items()
            if items[0].first and items[0].text == "#"}


def lint_raw(source, fn, declared_sync, headers):
    if "\\" in source:
        raise LintError("backslash in the source (line continuation, "
                        "universal character name or escape)")
    tokens = lex_c(source, strict=True)
    errors = []
    directives = directive_lines(tokens)
    seen_includes = set()
    code = []
    for token in tokens:
        items = directives.get(token.line)
        if items is None:
            code.append(token)
            continue
        if token is not items[0]:
            continue
        line = token.line
        texts = [item.text for item in items]
        if len(items) >= 2 and texts[1] == "include":
            target = items[2] if len(items) == 3 else None
            if target is None or target.kind != "str" \
                    or target.text[1:-1] not in ALLOWED_INCLUDES:
                errors.append("line %d: #include must be literally one of "
                              "\"m68k.h\", \"m68k_hand.h\", \"names.h\""
                              % line)
            elif target.text in seen_includes:
                errors.append("line %d: %s included twice"
                              % (line, target.text))
            else:
                seen_includes.add(target.text)
            continue
        if len(items) >= 3 and texts[1] == "define" \
                and items[2].kind == "id":
            name = items[2]
            if not re.fullmatch(r"[A-Z][A-Z0-9_]*", name.text):
                errors.append("line %d: #define %s: local constants are "
                              "UPPER_SNAKE_CASE" % (line, name.text))
            elif name.text in headers.header_macros \
                    or name.text in headers.denied:
                errors.append("line %d: #define %s redefines a header "
                              "name" % (line, name.text))
            if name.end < len(source) and source[name.end] == "(":
                errors.append("line %d: function-like macro %s; write a "
                              "static function" % (line, name.text))
            for body in items[3:]:
                if body.text in ("#", "##"):
                    errors.append("line %d: # or ## in a macro body"
                                  % line)
                    break
            errors.extend(lint_tokens(items[3:], fn, headers,
                                      expanded=False, fragment=True))
            continue
        errors.append("line %d: preprocessor directive #%s is not allowed "
                      "(only #include of the three headers and #define of a "
                      "constant)" % (line, texts[1] if len(texts) > 1 else ""))
    errors.extend(lint_tokens(code, fn, headers, expanded=False))
    errors.extend(lint_platform_prefix(code, headers))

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


def lint_platform_prefix(tokens, headers):
    pattern = re.compile(r"(?:%s)[A-Za-z0-9_]*"
                         % "|".join(re.escape(prefix)
                                    for prefix in PLATFORM_PREFIXES))
    for position, token in enumerate(tokens):
        if token.kind != "id" or not pattern.fullmatch(token.text):
            continue
        is_call = position + 1 < len(tokens) \
            and tokens[position + 1].text == "("
        if is_call and token.text not in headers.names_helpers:
            return ["line %d: calls platform function %s"
                    % (token.line, token.text)]
        if not is_call and token.text not in headers.header_macros:
            return ["line %d: uses platform identifier %s, which names.h "
                    "does not define" % (token.line, token.text)]
    return []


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


def lint_expanded(expanded, copy_path, fn, headers, registers):
    lines = candidate_lines_of_expansion(expanded, copy_path)
    errors = []
    by_line = {}
    for number, raw in lines:
        if raw.lstrip().startswith("#"):
            errors.append("after preprocessing, line %d: a directive "
                          "survived preprocessing (%s)" % (number,
                                                           raw.strip()))
            continue
        by_line[number] = by_line.get(number, "") + " " + raw
    last = max(by_line) if by_line else 0
    text = "\n".join(by_line.get(number, "")
                     for number in range(1, last + 1))
    try:
        tokens = lex_c(text, strict=False)
    except LintError as error:
        return errors + ["after preprocessing: %s" % error]
    errors.extend(lint_tokens(tokens, fn, headers, expanded=True,
                              registers=registers))
    return errors


def predecessors(info):
    result = {addr: [] for addr in info.addresses}
    for source, target in info.edges:
        result[target].append(source)
    return result


def natural_loop(info, head, back):
    preds = predecessors(info)
    body = {head, back}
    stack = [back]
    while stack:
        node = stack.pop()
        if node == head:
            continue
        for source in preds[node]:
            if source not in body:
                body.add(source)
                stack.append(source)
    return body


def writes_data_register(insn, register):
    if insn.op == "movem":
        return (not insn.extra.get("to_mem")
                and register in insn.extra.get("regs", []))
    if insn.op == "exg":
        return any(operand is not None and operand.mode == "dreg"
                   and operand.reg == register
                   for operand in (insn.src, insn.dst))
    if insn.op in READ_ONLY_DST_OPS:
        return False
    return (insn.dst is not None and insn.dst.mode == "dreg"
            and insn.dst.reg == register)


def immediate_word_definition(insn, register):
    if insn.dst is None or insn.dst.mode != "dreg" \
            or insn.dst.reg != register:
        return None
    if insn.op == "moveq" and insn.src is not None:
        return insn.src.value & 0xFFFF
    if insn.op == "move" and insn.size in (2, 4) and insn.src is not None \
            and insn.src.mode == "imm":
        return insn.src.value & 0xFFFF
    return None


def reaching_constant(info, start, register, excluded):
    preds = predecessors(info)
    values = set()
    seen = set()
    stack = [start]
    while stack:
        node = stack.pop()
        if node in seen:
            continue
        seen.add(node)
        insn = info.insns[node]
        constant = immediate_word_definition(insn, register)
        if constant is not None:
            values.add(constant)
            continue
        if writes_data_register(insn, register):
            return None, ("%06X writes d%d with something other than an "
                          "immediate" % (node, register))
        if node == info.entry:
            return None, ("d%d reaches the loop from the caller (no "
                          "immediate definition on the path from the entry)"
                          % register)
        for source in preds[node]:
            if source in excluded:
                continue
            stack.append(source)
    if not values:
        return None, "no definition of d%d reaches the loop" % register
    return values, None


def loop_shape_problem(info, head, back, body):
    preds = predecessors(info)
    for node in sorted(body):
        if node != head and any(source not in body for source in preds[node]):
            return ("%06X inside the loop is entered from outside it, so the "
                    "counter may bypass the head" % node)
        if node == back:
            continue
        if info.insns[node].flow == "ret":
            return "%06X inside the loop returns" % node
        for source, target in info.edges:
            if source == node and target not in body:
                return ("%06X leaves the loop before the dbf, so the back edge "
                        "can be skipped whatever the counter" % node)
    return None


def prove_loop_counts(info):
    proofs = {}
    for head, back in info.loops:
        insn = info.insns[back]
        if insn.op != "dbcc" or insn.cond != 1:
            proofs[head] = (None, "the back edge at %06X is %s, not dbf; "
                            "only a dbf counted from an immediate is proven"
                            % (back, insn.op))
            continue
        register = insn.dst.reg
        body = natural_loop(info, head, back)
        problem = loop_shape_problem(info, head, back, body)
        if problem is not None:
            proofs[head] = (None, problem)
            continue
        writer = next((addr for addr in sorted(body)
                       if addr != back
                       and writes_data_register(info.insns[addr], register)),
                      None)
        if writer is not None:
            proofs[head] = (None, "%06X inside the loop writes the counter "
                            "d%d" % (writer, register))
            continue
        if head == info.entry:
            proofs[head] = (None, "the loop head is the entry; the counter "
                            "comes from the caller")
            continue
        preds = predecessors(info)
        outside = [source for source in preds[head] if source not in body]
        values = set()
        reason = None
        for source in outside:
            found, reason = reaching_constant(info, source, register, body)
            if found is None:
                break
            values |= found
        if reason is not None or not values:
            proofs[head] = (None, reason or "no entry edge into the loop")
            continue
        count = min(values)
        proofs[head] = (count, "d%d is set from the immediate(s) %s before "
                        "the loop and the body never writes it; dbf takes the "
                        "back edge %d time(s) per entry"
                        % (register, ",".join("%d" % value
                                              for value in sorted(values)),
                           count))
    return proofs


def loop_override_errors(candidate, info, proofs):
    errors = []
    heads = {head for head, _back in info.loops}
    for key, needed in (("loop_zero_impossible", 1),
                        ("loop_one_impossible", 2)):
        for point in getattr(candidate, key):
            if point not in heads:
                errors.append("loop override %s=%06X names no loop head"
                              % (key, point))
                continue
            count, reason = proofs.get(point, (None, "no proof"))
            if count is None or count < needed:
                errors.append("loop override %s=%06X refused: the tool cannot "
                              "prove it (%s); remove it and let generated "
                              "states reach the count, or report the function "
                              "as blocked" % (key, point, reason))
    return errors


def sign_extend(value, bits):
    value &= (1 << bits) - 1
    if value & (1 << (bits - 1)):
        value -= 1 << bits
    return value


def constant_pool(info):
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
    values = sorted(pool)
    if len(values) > POOL_CAP:
        values = values[:POOL_CAP]
    return values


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


def emit_case_header(path, info, fn, candidate, proofs, pool, fields):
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
        "static void call_candidate(struct cpu *c)",
        "{",
        "  hand_%06X(c);" % fn,
        "}",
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
    zero = []
    one = []
    for head, _back in info.loops:
        count, _reason = proofs.get(head, (None, ""))
        zero.append("1" if count is not None and count >= 1 else "0")
        one.append("1" if count is not None and count >= 2 else "0")
    lines.append("static const uint8_t case_loop_proven_zero[%d] = { %s };"
                 % (max(1, len(zero)), ", ".join(zero) or "0"))
    lines.append("static const uint8_t case_loop_proven_one[%d] = { %s };"
                 % (max(1, len(one)), ", ".join(one) or "0"))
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
    lines.append("struct directed_state { uint16_t first, count; };")
    constraints = []
    state_entries = []
    for state in candidate.directed:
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
    lines.append("")
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines))


def emit_original(path, body):
    header = [
        "#include \"m68k.h\"",
        "#include \"bus.h\"",
        "",
        "#undef INSN",
        "void verify_leaf_original_insn(struct cpu *c, uint32_t pc);",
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
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(header) + "\n")
        handle.write(body)
        handle.write("\n")


SHF_WRITE = 0x1
SHF_MERGE = 0x10
SHF_TLS = 0x400
SHT_SYMTAB = 2
SHT_RELA = 4
STT_OBJECT = 1
STT_FUNC = 2
STT_SECTION = 3
STT_FILE = 4
STB_LOCAL = 0
SHN_UNDEF = 0
SHN_ABS = 0xFFF1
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
        raise VerifyError("mk/game.mk has no GAME_CFLAGS")
    words = match.group(1).replace("\\\n", " ").split()
    flags = [word for word in words if not word.startswith("-I")]
    if "-O2" not in flags:
        raise VerifyError("GAME_CFLAGS in mk/game.mk has no -O2: %s"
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
        ("game-trace", game + ["-DM68K_TRACE"], UNDEFINED_GAME_TRACE, False),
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
    global NAMES_ORIGIN
    NAMES_ORIGIN = copy_names_header(os.path.join(include_dir, "names.h"))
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
    env.pop("VERIFY_SEED_FILE", None)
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
    objects = [candidate_object]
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
    harness_path = os.path.join(TEST_DIR, "harness.c")
    case_path = os.path.join(work, "case_data.h")
    objects.append(cached_compile(
        harness_path, [harness_path, case_path],
        os.path.join(cache, "harness_%s.o" % suffix),
        [*sanitizer, *warning, "-DM68K_BUS_EXTERN"],
        ["-I" + PLATFORM, "-I" + work]))
    binary = os.path.join(work, "harness_%s" % suffix)
    link_objects(binary, objects, sanitizer)
    return binary


def run_harness(binary, seed, hidden, states, directed_variants, min_edge,
                sanitized):
    command = [binary, ROM, "stdin-hidden" if hidden else "stdin",
               str(states), str(directed_variants), str(min_edge)]
    try:
        result = subprocess.run(command, cwd=ROOT, capture_output=True,
                                text=True, env=compiler_env(sanitized),
                                input="%d\n" % seed, timeout=1800)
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


def record_file(path, lines):
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")


def choose_seed(argument):
    path = os.environ.pop("VERIFY_SEED_FILE", None)
    if path:
        try:
            with open(path, "r", encoding="utf-8") as handle:
                text = handle.read().strip()
        except OSError as error:
            raise VerifyError("cannot read VERIFY_SEED_FILE: %s" % error)
        token = text.split()[0] if text.split() else ""
        try:
            seed = int(token, 0)
        except ValueError:
            raise VerifyError("VERIFY_SEED_FILE does not contain a number")
        seed &= (1 << 64) - 1
        if seed < HIDDEN_SEED_MINIMUM:
            raise VerifyError("the hidden seed is below 2^40, so its digest "
                              "in result.txt could be searched; write a "
                              "random 64-bit number into VERIFY_SEED_FILE")
        index = os.environ.get("VERIFY_SEED_INDEX", "1")
        if not index.isdigit() or int(index) < 1:
            raise VerifyError("VERIFY_SEED_INDEX must be 1, 2, ...")
        if int(index) > 1:
            seed = int.from_bytes(hashlib.sha256(
                b"verify-leaf seed %d index %d" % (seed, int(index))).digest()
                [:8], "little") | (1 << 62)
        return seed, "hidden seed"
    if argument is not None:
        return argument & ((1 << 64) - 1), "argument"
    return secrets.randbits(63), "random"


HIDDEN_SEED_MINIMUM = 1 << 40


def seed_digest(seed):
    return hashlib.sha256(b"verify-leaf seed %d" % seed).hexdigest()[:16]


def seed_redactor(seed, hidden):
    if not hidden:
        return lambda text: text
    forms = sorted({"%d" % seed, "%x" % seed, "%X" % seed, "%#x" % seed,
                    "%d" % (seed - (1 << 64))}, key=len, reverse=True)
    pattern = re.compile("|".join(r"(?<![0-9A-Za-z])%s(?![0-9A-Za-z])"
                                  % re.escape(form) for form in forms))
    return lambda text: pattern.sub("(hidden seed)", text)


def analyse_original(entry, info, work):
    body, source_path = find_original(entry, info)
    if body is not None:
        return body, source_path, "build/gen", info
    regeneration = regenerate_gen(work)
    global GEN, FUNCTIONS_JSON
    GEN = regeneration
    FUNCTIONS_JSON = os.path.join(regeneration, "functions.json")
    record = load_function(entry)
    if record is None:
        raise VerifyError("function %06X is not in the regenerated analysis"
                          % entry)
    info = FunctionInfo(entry, record, read_rom())
    if not info.ok:
        raise VerifyError("not eligible in the regenerated analysis: %s"
                          % "; ".join(info.reasons))
    body, source_path = find_original(entry, info)
    if body is None:
        raise VerifyError("cannot find the translated body")
    return body, source_path, "regenerated", info


def min_edge_states(states):
    return max(2, states // 1000)


def preprocess(copy, include_dir):
    flags = game_cflags() + ["-I" + include_dir]
    result = run_command(["clang", "-E", *flags, copy])
    return result.stdout


READABILITY_ERRORS = ("R1", "R2", "R3", "R4", "R5", "R6", "R10")
READABILITY_WARNINGS = ("R7", "R8", "R9")
REGISTER_NAME_RE = re.compile(r"[ad][0-7]")
FLAG_FIELDS = frozenset("xnzvc")
FLAG_READ_CALLS = ("m68k_cc_", "m68k_get_ccr", "m68k_get_sr")
ADDRESS_MASKS = frozenset({0xFFFFFFFF, 0xFFFF0000, 0xFFFFFF00})
R4_DATA_DEFINES = os.path.join(ROOT, "tests", "verify_leaf",
                               "r4_data_defines.txt")


def r4_data_defines(fn):
    """The (name, value) #defines of fn that R4 must not flag: values in the
    RAM range that are data, each listed with its reason (AGENTS rule 16)."""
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
    """The 68000 drives 24 address lines, so a RAM address literal is
    0xE00000-0xFFFFFF or that range sign-extended; a larger value with any
    other top byte is data (a packed velocity pair, a fixed-point long)."""
    return RAM_BASE <= number <= 0xFFFFFF or number >= 0xFF000000 | RAM_BASE
NAMES_DEFINE_VALUE_RE = re.compile(
    r"^#define\s+([A-Za-z_]\w*)\s+(0x[0-9A-Fa-f]+|\d+)[uU]?\s*$", re.M)


class NamesView:
    """What the readability rules need from names.h."""

    def __init__(self, header_text):
        import hand_accept
        self.identifiers = frozenset(
            hand_accept.names_header_entries(header_text))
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


def call_arguments(tokens, open_index):
    """The token lists of each argument of the call whose '(' is at
    open_index, and the index of its ')'."""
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


def without_register_operands(tokens):
    kept = []
    index = 0
    while index < len(tokens):
        texts = [token.text for token in tokens[index:index + 6]]
        if (len(texts) == 6 and texts[0] == "c" and texts[1] == "->"
                and texts[2] in ("a", "d") and texts[3] == "["
                and texts[5] == "]"):
            index += 6
            continue
        kept.append(tokens[index])
        index += 1
    return kept


def reads_flag(tokens, tainted):
    for index, token in enumerate(tokens):
        if token.kind != "id":
            continue
        if (token.text in FLAG_FIELDS and index >= 2
                and tokens[index - 1].text == "->"
                and tokens[index - 2].text == "c"
                and not (index + 1 < len(tokens)
                         and tokens[index + 1].text == "=")):
            return "c->%s" % token.text
        if token.text.startswith(FLAG_READ_CALLS):
            return token.text
        if token.text in tainted and not (
                index > 0 and tokens[index - 1].text in ("->", ".")):
            return "%s (a copy of a flag)" % token.text
    return None


def statement_spans(tokens):
    """(target, value tokens) of each assignment or initialised declaration."""
    spans = []
    for index, token in enumerate(tokens):
        if token.text not in ("=", "|=", "&=", "^=", "+=", "-="):
            continue
        if index == 0 or tokens[index - 1].kind != "id":
            continue
        if index >= 2 and tokens[index - 2].text in ("->", "."):
            continue
        depth = 0
        end = index + 1
        while end < len(tokens):
            text = tokens[end].text
            if text in "([{":
                depth += 1
            elif text in ")]}":
                if depth == 0:
                    break
                depth -= 1
            elif text in (";", ",") and depth == 0:
                break
            end += 1
        spans.append((tokens[index - 1].text, tokens[index + 1:end]))
    return spans


def flag_tainted_locals(tokens):
    tainted = set()
    spans = statement_spans(tokens)
    changed = True
    while changed:
        changed = False
        for target, value in spans:
            if target not in tainted and reads_flag(value, tainted):
                tainted.add(target)
                changed = True
    return tainted


def condition_spans(tokens):
    spans = []
    for index, token in enumerate(tokens):
        if token.text in ("if", "while", "switch", "for") and \
                index + 1 < len(tokens) and tokens[index + 1].text == "(":
            arguments, _end = call_arguments(tokens, index + 1)
            spans.append((token.line, token.text,
                          [item for argument in arguments
                           for item in argument]))
        elif token.text == "?":
            depth = 0
            start = index - 1
            while start >= 0:
                text = tokens[start].text
                if text in ")]":
                    depth += 1
                elif text in "([":
                    if depth == 0:
                        break
                    depth -= 1
                elif depth == 0 and text in (";", "{", "}", ",", "=",
                                             "return", "?", ":"):
                    break
                start -= 1
            spans.append((token.line, "?:", tokens[start + 1:index]))
    return spans


def readability_findings(source, insn_count, names, data_defines=frozenset()):
    """Review 0006 C2: (rule, 'error'|'warning', detail) for a source."""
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

    for token in code:
        if token.text == "goto":
            add("R1", "line %d: goto" % token.line)
    for token in tokens:
        if token.kind == "id" and REGISTER_NAME_RE.fullmatch(token.text):
            add("R2", "line %d: an identifier named after the register %s; "
                "name it for what it holds" % (token.line, token.text))
            break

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
                "names.h name; add one with tools/names.py" % (line, name))

    for index, token in enumerate(code):
        if token.text not in ALLOWED_RDWR or index + 1 >= len(code) or \
                code[index + 1].text != "(":
            continue
        arguments, _end = call_arguments(code, index + 1)
        address_tokens = without_register_operands(arguments[0])
        for item in address_tokens:
            if item.kind == "num":
                add("R5", "line %d: the literal %s in the address of %s; "
                    "use a names.h address or field" % (item.line, item.text,
                                                         token.text))
            elif item.kind == "id" and item.text in defines \
                    and item.text not in names.identifiers:
                add("R5", "line %d: the local #define %s in the address of "
                    "%s; use a names.h address or field"
                    % (item.line, item.text, token.text))

    tainted = flag_tainted_locals(code)
    for line, kind, condition in condition_spans(code):
        flag = reads_flag(condition, tainted)
        if flag:
            add("R6", "line %d: the %s condition reads %s; compare the "
                "values instead of the condition codes" % (line, kind, flag))

    charges = [index for index, token in enumerate(code)
               if token.text == "CHARGE"]
    for index in charges:
        if index + 1 < len(code) and code[index + 1].text == "(":
            arguments, _end = call_arguments(code, index + 1)
            argument = [item for part in arguments for item in part]
            for position in range(len(argument) - 1):
                if argument[position].text == "-" and \
                        argument[position + 1].kind == "num":
                    add("R7", "line %d: CHARGE subtracts %s"
                        % (code[index].line, argument[position + 1].text))
                    break

    if insn_count > 2:
        exits = sum(1 for token in code if token.text == "m68k_rts")
        syncs = sum(1 for token in code if token.text == "SYNC")
        flag_calls = sum(1 for token in code
                         if token.text.startswith("m68k_flags_"))
        brace_only = {"{", "}", ";"}
        lines = {token.line for token in code}
        lines -= {line for line in lines
                  if all(token.text in brace_only for token in code
                         if token.line == line)}
        if len(lines) > 3 * insn_count:
            add("R8", "%d lines for %d instructions (more than 3 per "
                "instruction)" % (len(lines), insn_count))
        if len(charges) > exits + syncs + 2:
            add("R9", "%d CHARGE for %d exits and %d SYNC"
                % (len(charges), exits, syncs))
        if flag_calls > 2 * (exits + syncs):
            add("R10", "%d m68k_flags_ calls for %d exits and %d SYNC; set "
                "the flags once per exit" % (flag_calls, exits, syncs))
    return findings


def rule_order(rule):
    return int(rule[1:])


def readability_verdict(fn, candidate, findings):
    """Lines to print, whether readability fails the run, and the debt the
    run was allowed.  Debt applies only to the shipped bytes of a function on
    src/game/hand/readability_debt.txt, and only when the rules it breaks
    are exactly the listed ones, so a function that became clean (or worse)
    fails until its line is changed."""
    import hand_accept
    errors = sorted({rule for rule, kind, _ in findings if kind == "error"},
                    key=rule_order)
    lines = ["readability: %s %s: %s" % (rule, kind, detail)
             for rule, kind, detail in sorted(
                 findings, key=lambda item: rule_order(item[0]))]
    shipped = os.path.realpath(hand_accept.function_dir(fn))
    listed = None
    if os.path.realpath(os.path.dirname(candidate.source_path)) == shipped:
        listed = hand_accept.read_readability_debt().get(fn)
    if listed is None:
        lines.append("readability: %s" % (
            "errors %s" % ",".join(errors) if errors else "clean"))
        return {"lines": lines, "failure": bool(errors), "debt": ()}
    if list(listed) != errors:
        lines.append("readability: %06X is on %s with %s but its source "
                     "breaks %s; change that line"
                     % (fn, hand_accept.relative(hand_accept.READABILITY_DEBT),
                        ",".join(listed), ",".join(errors) or "nothing"))
        return {"lines": lines, "failure": True, "debt": ()}
    lines.append("readability: errors %s accepted as listed debt (%s)"
                 % (",".join(errors),
                    hand_accept.relative(hand_accept.READABILITY_DEBT)))
    return {"lines": lines, "failure": False, "debt": tuple(errors)}


def names_identity_lines(source, include_dir):
    import hand_accept
    with open(os.path.join(include_dir, "names.h"), "r",
              encoding="utf-8") as handle:
        header = handle.read()
    return [
        "names_origin=%s" % NAMES_ORIGIN,
        "names_sha256=%s" % hashlib.sha256(header.encode()).hexdigest(),
        "names_used=%s" % hand_accept.format_names_used(
            hand_accept.names_used(source, header)),
    ]


def static_verification(candidate, info, fn, work):
    include_dir, copy = prepare_isolation(work, candidate)
    headers = load_header_info(include_dir)
    errors = []
    try:
        errors.extend(lint_raw(candidate.source, fn, candidate.sync, headers))
    except LintError as error:
        errors.append(str(error))
    if errors:
        raise VerifyError("lint: " + "; ".join(errors))
    try:
        expanded = preprocess(copy, include_dir)
    except VerifyError as error:
        raise VerifyError("the candidate does not preprocess:\n%s" % error)
    errors.extend(lint_expanded(expanded, copy, fn, headers,
                                original_registers(info)))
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
    proofs = prove_loop_counts(info)
    errors.extend(loop_override_errors(candidate, info, proofs))
    name_problem = check_meta_name(candidate, fn)
    if name_problem is not None:
        errors.append(name_problem)
    if errors:
        raise VerifyError("; ".join(errors))
    objects, lines = check_candidate_objects(work, fn, copy, include_dir)
    return objects, lines, proofs, include_dir


NAMES_ORIGIN = "-"


def check_label(label):
    if not re.fullmatch(r"[A-Za-z0-9_.-]*", label) or label.startswith(".") \
            or label in ("cache", "translation", "include", "source"):
        raise VerifyError("--label may hold only letters, digits, '_', '-' "
                          "and '.', must not start with '.' and must not be "
                          "cache, translation, include or source")
    return label


def verify(args):
    started = time.monotonic()
    fn = address(args.fn)
    seed, seed_source = choose_seed(args.seed)
    seed_label = ("(hidden seed)" if seed_source == "hidden seed"
                  else "%d" % seed)
    label = check_label(args.label or "")
    work = os.path.join(WORK_ROOT, "%06X" % fn, label)
    os.makedirs(work, exist_ok=True)
    result_path = os.path.join(work, "result.txt")
    min_edge = min_edge_states(args.states)
    hidden = seed_source == "hidden seed"
    redact = seed_redactor(seed, hidden)
    lines = [
        "verify-leaf FN=%06X" % fn,
        ("seed=(hidden seed) seed_digest=%s" % seed_digest(seed) if hidden
         else "seed=%d (%s)" % (seed, seed_source)),
        "states=%d" % args.states,
        "directed_variants=%d" % args.directed_variants,
        "min_edge_states=%d" % min_edge,
    ]
    digest = {"source": "-"}

    def finish(ok, reason, detail=()):
        elapsed = time.monotonic() - started
        peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
        lines.extend(detail)
        lines.append("elapsed=%.2fs peak_rss_kb=%d" % (elapsed, peak))
        if ok:
            last = ("PASS: verify-leaf FN=%06X states=%d coverage=%d/%d "
                    "edges=%d/%d rarest_edge=%d seed=%s source=%s"
                    % (fn, ok["valid"], ok["insns"], ok["insns_total"],
                       ok["edges"], ok["edges_total"], ok["rarest"],
                       seed_label, digest["source"]))
            if digest.get("debt"):
                last += " readability_debt=%s" % ",".join(digest["debt"])
        else:
            last = "FAIL: verify-leaf FN=%06X seed=%s %s" % (fn, seed_label,
                                                             reason)
        lines.append(last)
        record_file(result_path, [redact(line) for line in lines])
        if detail:
            print(redact("\n".join(detail)))
        if ok:
            print("\n".join(digest.get("names", ())))
        print(redact(last))
        return 0 if ok else 1

    try:
        ensure_translation(os.path.join(work, "translation"))
        rom = read_rom()
        try:
            record = load_function(fn)
        except VerifyError:
            private_translation(os.path.join(work, "translation"))
            record = load_function(fn)
        if record is None:
            raise VerifyError("not a function in the analysis")
        info = FunctionInfo(fn, record, rom)
        if not info.ok:
            raise VerifyError("not eligible: %s" % "; ".join(info.reasons))
        candidate = load_candidate(
            fn, len(rom),
            directory=os.path.abspath(args.candidate) if args.candidate
            else None,
            source=args.source, meta=args.meta, states=args.states_file,
            sync=args.sync)
        digest["source"] = sha256_text(candidate.source)[:16]
        lines.append("candidate=%s" % candidate.source_path)
        lines.append("source_sha256=%s" % sha256_text(candidate.source))
        body, source_path, source_kind, info = analyse_original(
            fn, info, work)
        objects, object_lines, proofs, include_dir = static_verification(
            candidate, info, fn, work)
        digest["names"] = names_identity_lines(candidate.source, include_dir)
        lines.extend(digest["names"])
        with open(os.path.join(include_dir, "names.h"), "r",
                  encoding="utf-8") as handle:
            findings = readability_findings(
                candidate.source, len(info.addresses),
                NamesView(handle.read()), r4_data_defines(fn))
        readability = readability_verdict(fn, candidate, findings)
        lines.extend(readability["lines"])
        lines.extend(object_lines)
        for head, (count, reason) in sorted(proofs.items()):
            lines.append("loop %06X: %s%s" % (
                head, "count proven, " if count is not None
                else "count not proven, ", reason))
        pool = constant_pool(info)
        fields = cpu_struct_fields(os.path.join(work, "include", "m68k.h"))
        emit_case_header(os.path.join(work, "case_data.h"), info, fn,
                         candidate, proofs, pool, fields)
        emit_original(os.path.join(work, "original.c"), body)
        lines.append("original=%s (%s)" % (source_path, source_kind))
        lines.append("name=%s" % (candidate.name or "-"))
        lines.append("sync=%s"
                     % ",".join("%06X" % item for item in candidate.sync))
        lines.append("cpu fields compared: %s"
                     % ",".join(name for name, _array in fields))
    except VerifyError as error:
        return finish(False, str(error))

    builds = [
        ("O2", "harness-O2", False),
        ("O1+ubsan+asan", "harness-sanitizer", True),
    ]
    summaries = []
    for name, object_name, sanitized in builds:
        try:
            binary = build_harness(work, fn, objects[object_name], sanitized)
            marker, output = run_harness(
                binary, seed, hidden, args.states, args.directed_variants,
                min_edge, sanitized)
        except VerifyError as error:
            lines.append("build %s: %s" % (name, error))
            detail = ["build %s failed:" % name] + str(error).splitlines()
            return finish(False, "%s build failed" % name, detail)
        if marker is None:
            return finish(False, "%s build produced no result" % name)
        fields = dict(re.findall(r"(\w+)=(\S+)", marker))
        lines.append("build %s: %s" % (name, marker))
        if fields.get("status") != "PASS":
            detail = [line for line in output.splitlines()
                      if not line.startswith("RESULT ")]
            return finish(False, fields.get("reason", "comparison failed"),
                          detail[:300])
        if not summaries:
            lines.extend(line for line in output.splitlines()
                         if not line.startswith("RESULT "))
        summaries.append(fields)

    first = summaries[0]
    lines.append("both builds agree")
    if readability["failure"]:
        return finish(False, "readability", readability["lines"])
    print("\n".join(readability["lines"]))
    counts = {
        "valid": int(first["valid"]),
        "insns": int(first["insns"]),
        "insns_total": int(first["insns_total"]),
        "edges": int(first["edges"]),
        "edges_total": int(first["edges_total"]),
        "rarest": int(first["rarest_edge"]),
    }
    digest["debt"] = readability["debt"]
    return finish(counts, "", ())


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
                 and all(item["kind"] == "rts" for item in record["exits"]))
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


# Review 0006, verdict: size ceilings per tier. "pilot" also wants a function
# a movie executes and no stub; "weak" wants every loop count proven.
TIERS = {
    "pilot": {"insns": 12, "sync": 0, "loops": 0, "bases": 1,
              "executed": True, "stubs": False, "proven_loops": True},
    "weak": {"insns": 30, "sync": 2, "loops": 1, "bases": None,
             "executed": False, "stubs": True, "proven_loops": True},
    "strong": {"insns": 80, "sync": 8, "loops": None, "bases": None,
               "executed": False, "stubs": True, "proven_loops": False},
}
MEMORY_BASE_MODES = frozenset({"ind", "postinc", "predec", "disp", "index"})


def base_registers(info):
    """Address registers the function dereferences, a7 aside: saving and
    restoring registers on the stack is not an operand that can alias the
    game's data the way two object pointers can."""
    registers = set()
    for addr in info.addresses:
        insn = info.insns[addr]
        for operand in (insn.src, insn.dst):
            if operand is not None and operand.mode in MEMORY_BASE_MODES \
                    and operand.reg != 7:
                registers.add(operand.reg)
    return registers


def sync_points_needed(info):
    """Sync points beyond the entry that the lump cap and the loops need,
    or None when an extra cannot be bounded."""
    weights = {}
    items = info.record["instructions"]
    for index, addr in enumerate(info.addresses):
        if items[index].get("extra") and items[index].get("max_extra") is None:
            return None
        low, high = extra_range(info.insns[addr], items[index])
        weights[addr] = (items[index]["cost"] + low,
                         items[index]["cost"] + high)
    suggestion = suggest_sync(info, weights)
    return None if suggestion is None else len(suggestion)


def tier_filter(args):
    limits = dict(TIERS[args.tier]) if args.tier else {
        "insns": None, "sync": None, "loops": None, "bases": None,
        "executed": False, "stubs": True, "proven_loops": False}
    for key in ("insns", "sync", "loops", "bases"):
        value = getattr(args, "max_" + key)
        if value is not None:
            limits[key] = value
    if args.executed:
        limits["executed"] = True
    if args.no_stubs:
        limits["stubs"] = False
    return limits


def tier_problem(limits, shape):
    for key in ("insns", "sync", "loops", "bases"):
        if limits[key] is not None and (shape[key] is None
                                        or shape[key] > limits[key]):
            return key
    if limits["executed"] and not shape["movies"]:
        return "executed"
    if not limits["stubs"] and shape["insns"] == 1:
        return "stub"
    if limits["proven_loops"] and not shape["proven"]:
        return "loop count"
    return None


def eligible(args):
    ensure_translation(os.path.join(WORK_ROOT, "eligible", "translation"))
    rom = read_rom()
    try:
        rows, eligible_count, total, callers = collect_eligible(rom)
    except VerifyError:
        private_translation(os.path.join(WORK_ROOT, "eligible", "translation"))
        rows, eligible_count, total, callers = collect_eligible(rom)
    print("verify-leaf-eligible: %d functions, easiest first"
          % eligible_count)
    print("columns: rank ADDR name insns bytes loops mem branches edges "
          "callers subsystem name; rank is 1-based and starts at 1")
    print("filters: SUBSYSTEM=<name> FROM=<rank> TO=<rank>; rank is the "
          "unfiltered 1-based rank")
    print("order: insns, loops, mem, bytes, address; ranks are stable only "
          "while the analysis database (build/gen/functions.json) is "
          "unchanged")
    names = column_map(os.path.join(NAMES_DB, "functions.txt"))
    subsystems = column_map(os.path.join(DB, "subsystems.txt"))
    limits = tier_filter(args)
    filtering = any(limits[key] is not None
                    for key in ("insns", "sync", "loops", "bases")) \
        or limits["executed"] or not limits["stubs"]
    if filtering:
        import hand_accept
        print("tier filter: %s" % " ".join(
            "%s=%s" % (key, "-" if value is None else value)
            for key, value in sorted(limits.items())))
    last = len(rows)
    if args.limit and args.limit > 0:
        last = min(last, args.limit)
    if args.rank_to:
        last = min(last, args.rank_to)
    first = args.rank_from if args.rank_from and args.rank_from > 0 else 1
    shown = 0
    for rank, (entry, info, record) in enumerate(rows, 1):
        if rank < first or rank > last:
            continue
        subsystem = subsystems.get(entry, "-")
        if args.subsystem is not None and subsystem != args.subsystem:
            continue
        name = record.get("name") or "fn_%06X" % entry
        entries = callers.get(entry, [])
        extra = ""
        if filtering:
            proofs = prove_loop_counts(info)
            shape = {
                "insns": len(info.addresses),
                "sync": sync_points_needed(info),
                "loops": len(info.loops),
                "bases": len(base_registers(info)),
                "movies": hand_accept.movies_executing(entry) or [],
                "proven": all(count is not None
                              for count, _reason in proofs.values()),
            }
            if tier_problem(limits, shape) is not None:
                continue
            extra = " sync=%s bases=%d movies=%s" % (
                "?" if shape["sync"] is None else shape["sync"],
                shape["bases"], ",".join(shape["movies"]) or "none")
        print("rank=%d %06X %s insns=%d bytes=%d loops=%d mem=%d branches=%d "
              "edges=%d callers=%d:%s subsystem=%s name=%s%s"
              % (rank, entry, name, len(info.addresses), record["bytes"],
                 len(info.loops), info.memory_uses, info.branches,
                 info.branch_edges, len(entries),
                 ",".join("%06X" % item for item in entries[:3]),
                 subsystem, names.get(entry, "-"), extra))
        shown += 1
    print("total: %d eligible of %d functions (shown %d)"
          % (eligible_count, total, shown))
    return 0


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


def lumps(args):
    fn = address(args.fn)
    label = check_label(args.label)
    work = os.path.join(WORK_ROOT, "%06X" % fn, label)
    ensure_translation(os.path.join(work, "translation"))
    rom = read_rom()
    try:
        record = load_function(fn)
    except VerifyError:
        private_translation(os.path.join(work, "translation"))
        record = load_function(fn)
    if record is None:
        raise VerifyError("not a function in the analysis")
    info = FunctionInfo(fn, record, rom)
    if not info.ok:
        raise VerifyError("not eligible: %s" % "; ".join(info.reasons))
    sync = {fn}
    listed = []
    for item in (args.sync or "").split(","):
        if not item.strip():
            continue
        point = address(item.strip())
        if point == fn:
            raise VerifyError("SYNC= lists the entry %06X; the entry is "
                              "always a sync point" % fn)
        if point not in info.insns:
            raise VerifyError("sync point %06X is not an instruction start"
                              % point)
        sync.add(point)
        listed.append(point)
    os.makedirs(work, exist_ok=True)
    body, source_path, source_kind, info = analyse_original(fn, info, work)
    rules = emitted_extra_rules(body)
    names = column_map(os.path.join(NAMES_DB, "functions.txt"))
    subsystems = column_map(os.path.join(DB, "subsystems.txt"))
    print("verify-leaf-lumps FN=%06X subsystem=%s name=%s"
          % (fn, subsystems.get(fn, "-"), names.get(fn, "-")))
    print("sync=entry %06X%s"
          % (fn, "" if not listed else " plus "
             + ",".join("%06X" % item for item in sorted(listed))))
    print("costs: base= and max extra= are from build/gen/functions.json; the "
          "taken/not-taken, DBcc and per-register extras are from the emitted "
          "body (%s)" % source_path)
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
              % (addr, format_insn(insn), items[index]["cost"], extra,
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
        print("suggest SYNC=%s" % ",".join("%06X" % addr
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


CHECK_SEED_BASE = 20261209
CHECK_CASE_KEYS = {"fn", "states", "shape", "expect", "seed", "open",
                   "readability"}


def read_case(directory):
    path = os.path.join(directory, "expect.txt")
    try:
        with open(path, "r", encoding="utf-8") as handle:
            text = handle.read()
    except OSError as error:
        raise VerifyError("cannot read %s: %s" % (path, error))
    case = {"expect": []}
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip():
            continue
        key, sep, value = line.partition("=")
        if not sep or key not in CHECK_CASE_KEYS:
            raise VerifyError("%s:%d: expected one of %s=<value>"
                              % (path, number, ", ".join(sorted(
                                  CHECK_CASE_KEYS))))
        if key == "expect":
            case["expect"].append(value)
        else:
            case[key] = value
    if "fn" not in case:
        raise VerifyError("%s has no fn=" % path)
    case["fn"] = address(case["fn"])
    case["states"] = int(case.get("states", "400"), 0)
    case["seed"] = int(case.get("seed", str(CHECK_SEED_BASE + case["fn"])),
                       0)
    case["name"] = os.path.basename(directory)
    case["directory"] = directory
    return case


def case_directories(kind):
    root = os.path.join(TEST_DIR, kind)
    if not os.path.isdir(root):
        raise VerifyError("%s is missing" % root)
    return [os.path.join(root, name) for name in sorted(os.listdir(root))
            if os.path.isdir(os.path.join(root, name))]


def readability_outcome(case, label, code, last, output):
    """For a case with readability=<rules>: the run must have compared equal
    on both builds and then failed on exactly those error rules."""
    wanted = case["readability"]
    result = os.path.join(WORK_ROOT, "%06X" % case["fn"], label, "result.txt")
    try:
        with open(result, "r", encoding="utf-8") as handle:
            agreed = "both builds agree" in handle.read().splitlines()
    except OSError:
        agreed = False
    errors = re.findall(r"^readability: errors (\S+)$", output, re.M)
    if code == 0 or not last.endswith(" readability"):
        return "did not fail on readability"
    if not agreed:
        return "the comparison did not pass before the readability verdict"
    if errors != [wanted]:
        return "broke %s, expected %s" % (errors[0] if errors else "nothing",
                                           wanted)
    return None


def check_readability_debt():
    """The debt checker on a private debt list, so the real list may be
    empty: listed rules must be exactly the broken ones, only for the
    shipped bytes; an unlisted function gets no debt; and only the four
    functions shipped before the rules may be listed."""
    import hand_accept

    class Shipped:
        pass

    problems = []
    address = min(hand_accept.READABILITY_DEBT_ALLOWED)
    rules = ("R3", "R5")
    shipped = Shipped()
    shipped.source_path = os.path.join(hand_accept.function_dir(address),
                                       "fn_%06X.c" % address)
    staged = Shipped()
    staged.source_path = os.path.join(ROOT, "build", "hand", "accept",
                                      "fn_%06X" % address,
                                      "fn_%06X.c" % address)
    broken = [(rule, "error", "-") for rule in rules]
    listed_cases = (
        ("listed rules on the shipped bytes", shipped, broken, False),
        ("the same rules on staged bytes (hand-accept)", staged, broken,
         True),
        ("a listed function that became clean", shipped, [], True),
        ("a listed function breaking one more rule", shipped,
         broken + [("R1", "error", "-")], True),
    )
    empty_cases = (
        ("an unlisted function breaking rules", shipped, broken, True),
        ("an unlisted clean function", shipped, [], False),
    )
    saved = hand_accept.READABILITY_DEBT
    directory = os.path.join(WORK_ROOT, "check-readability-debt")
    os.makedirs(directory, exist_ok=True)
    hand_accept.READABILITY_DEBT = os.path.join(directory, "debt.txt")
    try:
        for listing, cases in (("%06X %s\n" % (address, ",".join(rules)),
                                listed_cases),
                               ("# no debt\n", empty_cases)):
            with open(hand_accept.READABILITY_DEBT, "w") as handle:
                handle.write(listing)
            for what, candidate, findings, should_fail in cases:
                verdict = readability_verdict(address, candidate, findings)
                if verdict["failure"] != should_fail:
                    problems.append("%s: failure=%s"
                                    % (what, verdict["failure"]))
        with open(hand_accept.READABILITY_DEBT, "w") as handle:
            handle.write("02B758 R5\n")
        try:
            hand_accept.read_readability_debt()
            problems.append("a function not shipped before the rules was "
                            "accepted on the debt list")
        except hand_accept.AcceptError:
            pass
    finally:
        hand_accept.READABILITY_DEBT = saved
    return problems


def run_verifier_subprocess(case, label):
    command = [sys.executable, os.path.join(TOOLS, "verify_leaf.py"),
               "verify", "--fn", "%06X" % case["fn"],
               "--states", str(case["states"]), "--seed", str(case["seed"]),
               "--candidate", case["directory"], "--label", label]
    env = dict(os.environ)
    env.pop("VERIFY_SEED_FILE", None)
    result = subprocess.run(command, cwd=ROOT, capture_output=True,
                            text=True, env=env)
    output = result.stdout + result.stderr
    last = ""
    for line in output.splitlines():
        if line.startswith("PASS:") or line.startswith("FAIL:"):
            last = line
    return result.returncode, last, output


def game_compile_lines(source):
    objects = [os.path.join("build", directory,
                            os.path.splitext(source)[0] + ".o")
               for directory in ("game-obj", "game-obj-trace")]
    result = run_command(["make", "-n", "--no-print-directory", "-W", source,
                          *objects])
    lines = [line for line in result.stdout.splitlines()
             if " -c %s " % source in " %s " % line]
    if len(lines) != 2:
        raise VerifyError("make -n printed %d compile lines for %s, "
                          "expected the game and the trace object:\n%s"
                          % (len(lines), source, result.stdout))
    return lines


def compile_line_flags(line):
    words = line.split()
    flags = []
    skip = False
    for word in words[1:]:
        if skip:
            skip = False
            continue
        if word in ("-MF", "-o", "-c"):
            skip = True
            continue
        if word == "-MMD":
            continue
        flags.append(word)
    return flags


def check_game_flags(source):
    game, trace = game_compile_lines(source)
    expected = game_cflags()
    problems = []
    for label, line, extra in (("game", game, []),
                               ("trace", trace, ["-DM68K_TRACE"])):
        flags = compile_line_flags(line)
        includes = [flag for flag in flags if flag.startswith("-I")]
        others = [flag for flag in flags if not flag.startswith("-I")]
        if others != expected + extra:
            problems.append("%s object is compiled with %s but verify-leaf "
                            "compiles with %s" % (label, " ".join(others),
                                                  " ".join(expected + extra)))
        if includes != ["-Isrc/platform", "-Ibuild/gen"]:
            problems.append("%s object searches %s; verify-leaf isolates "
                            "src/platform and build/gen only"
                            % (label, " ".join(includes)))
    if problems:
        raise VerifyError("; ".join(problems))
    return " ".join(expected)


def process_snapshot(marker):
    seen = []
    for pid in os.listdir("/proc"):
        if not pid.isdigit():
            continue
        try:
            with open("/proc/%s/cmdline" % pid, "rb") as handle:
                cmdline = handle.read().replace(b"\0", b" ").decode(
                    "utf-8", "replace")
        except OSError:
            continue
        if marker not in cmdline:
            continue
        try:
            with open("/proc/%s/environ" % pid, "rb") as handle:
                environ = handle.read().replace(b"\0", b" ").decode(
                    "utf-8", "replace")
        except OSError:
            environ = ""
        seen.append((cmdline, environ))
    return seen


def run_watched(command, env, marker):
    """Run command, sampling the command line and environment of every
    process whose command line holds marker until it ends."""
    seen = []
    with tempfile.TemporaryFile("w+") as sink:
        process = subprocess.Popen(command, cwd=ROOT, env=env, text=True,
                                   stdout=sink, stderr=subprocess.STDOUT)
        while process.poll() is None:
            seen.extend(process_snapshot(marker))
            time.sleep(0.005)
        sink.seek(0)
        output = sink.read()
    return process.returncode, output, seen


def seed_leaks(seed, texts):
    forms = {"%d" % seed, "%x" % seed, "%X" % seed}
    return [form for form in sorted(forms)
            if any(form in text for text in texts)]


def check_hidden_seed(accepted_cases, mutant_cases):
    """MF4: a hidden seed is in no output, result.txt or command line."""
    import hand_accept
    directory = os.path.join(WORK_ROOT, "check-hidden-seed")
    shutil.rmtree(directory, ignore_errors=True)
    os.makedirs(directory)
    seed = secrets.randbits(64) | (1 << 62)
    seed_file = os.path.join(directory, "seed.txt")
    descriptor = os.open(seed_file, os.O_WRONLY | os.O_CREAT | os.O_EXCL,
                         0o600)
    with os.fdopen(descriptor, "w") as handle:
        handle.write("%d\n" % seed)
    env = dict(os.environ, VERIFY_SEED_FILE=seed_file)
    problems = []
    mutant = next(case for case in mutant_cases
                  if case["name"] == "wrong-carry-flag")
    passing = next(case for case in accepted_cases
                   if case["name"] == "straight_line")
    runs = ((mutant, "check-hidden-seed-fail", 400, False),
            (passing, "check-hidden-seed-pass", 20000, True))
    harness_lines = 0
    for case, label, states, should_pass in runs:
        marker = os.path.join(WORK_ROOT, "%06X" % case["fn"], label)
        command = [sys.executable, os.path.join(TOOLS, "verify_leaf.py"),
                   "verify", "--fn", "%06X" % case["fn"],
                   "--states", str(states), "--candidate", case["directory"],
                   "--label", label]
        code, output, seen = run_watched(command, env, marker)
        last = [line for line in output.splitlines()
                if line.startswith(("PASS:", "FAIL:"))]
        last = last[-1] if last else ""
        if should_pass != (code == 0 and last.startswith("PASS:")):
            problems.append("%s ended with %r" % (label, last))
        if "seed=(hidden seed)" not in last:
            problems.append("%s: the last line does not say seed=(hidden "
                            "seed): %r" % (label, last))
        if not should_pass and "(seed=(hidden seed))" not in output:
            problems.append("%s printed no failing-state report with a "
                            "hidden seed" % label)
        try:
            with open(os.path.join(marker, "result.txt"), "r",
                      encoding="utf-8") as handle:
                result = handle.read()
        except OSError as error:
            problems.append("%s: %s" % (label, error))
            result = ""
        if "seed_digest=" not in result:
            problems.append("%s: result.txt has no seed_digest" % label)
        harness = [item for item in seen
                   if re.match(r"\S*/harness_(o2|san) ", item[0])]
        harness_lines += len(harness)
        texts = [output, result] + [item[0] for item in seen] \
            + [item[1] for item in harness]
        for form in seed_leaks(seed, texts):
            problems.append("%s: the hidden seed (as %s digits) appears in "
                            "the output, result.txt or a command line"
                            % (label, "hex" if form != "%d" % seed
                               else "decimal"))
        for cmdline, environ in harness:
            if "VERIFY_SEED_FILE" in environ:
                problems.append("%s: the harness inherits VERIFY_SEED_FILE"
                                % label)
                break
    if harness_lines == 0:
        problems.append("no harness command line was sampled, so the "
                        "process-list test proved nothing")
    plain = dict(os.environ)
    plain.pop("VERIFY_SEED_FILE", None)
    for extra, environment in ((["--seed", "7"], env), ([], plain)):
        result = subprocess.run(
            [sys.executable, os.path.join(TOOLS, "hand_accept.py"), "accept",
             "%06X" % passing["fn"], *extra],
            cwd=ROOT, env=environment, capture_output=True, text=True)
        last = (result.stdout.strip().splitlines() or [""])[-1]
        if result.returncode == 0 or "seed" not in last:
            problems.append("hand-accept %s did not refuse: %r"
                            % (" ".join(extra) or "without VERIFY_SEED_FILE",
                               last))
    if hand_accept.record_seed_problem(
            "PASS: verify-leaf FN=02B758 states=20000 coverage=5/5 edges=4/4 "
            "rarest_edge=20000 seed=3752967049569593825 source=0") is None:
        problems.append("an accepted.txt with a numeric seed is not refused")
    if hand_accept.record_seed_problem(
            "PASS: verify-leaf FN=02B758 states=20000 coverage=5/5 edges=4/4 "
            "rarest_edge=20000 seed=(hidden seed) source=0") is not None:
        problems.append("an accepted.txt with a hidden seed is refused")
    os.unlink(seed_file)
    return problems, harness_lines


def check_names_identity_shipped():
    """End to end through hand-verify, when a shipped function records a
    used names.h value; None when none does."""
    import hand_accept
    lines = hand_accept.read_replacements()
    chosen = None
    for address in sorted(lines):
        recorded = hand_accept.read_names_record(
            hand_accept.function_dir(address))
        if recorded and any(value.startswith("0x")
                            for value in recorded.values()):
            chosen = address, recorded
            break
    if chosen is None:
        return None
    address, recorded = chosen
    name = next(key for key, value in sorted(recorded.items())
                if value.startswith("0x"))
    directory = os.path.join(WORK_ROOT, "check-names-identity")
    shutil.rmtree(directory, ignore_errors=True)
    os.makedirs(directory)
    with open(NAMES_HEADER, "r", encoding="utf-8") as handle:
        header = handle.read()
    old = recorded[name]
    new = "0x%X%s" % (int(old.rstrip("uU"), 16) + 2,
                      "u" if old.endswith("u") else "")
    pattern = re.compile(r"^(#define\s+%s\s+)\S+$" % re.escape(name), re.M)
    variants = {
        "changed": (pattern.sub(lambda m: m.group(1) + new, header, count=1),
                    "names changed: %s old=%s new=%s" % (name, old, new)),
        "added": (header.replace("#endif", "#define check_names_identity_"
                                 "unrelated 0xFFFF00u\n#endif"), None),
    }
    problems = []
    for variant, (text, expected) in variants.items():
        path = os.path.join(directory, "names_%s.h" % variant)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        result = subprocess.run(
            [sys.executable, os.path.join(TOOLS, "hand_accept.py"), "verify",
             "%06X" % address, "--states", "200", "--names-header", path],
            cwd=ROOT, capture_output=True, text=True)
        last = (result.stdout.strip().splitlines() or [""])[-1]
        if expected is not None and (result.returncode == 0
                                     or expected not in last):
            problems.append("hand-verify %06X against names.h with %s "
                            "changed: %r" % (address, name, last))
        if expected is None and result.returncode != 0:
            problems.append("hand-verify %06X against names.h with an "
                            "unrelated name added failed: %r"
                            % (address, last))
    return problems, "%06X %s %s->%s" % (address, name, old, new)


SELFTEST_NAMES = os.path.join(TEST_DIR, "selftest", "names_identity")
SELFTEST_NAMES_FN = 0x00F000


def check_names_identity():
    """MF2 on a synthetic fixture: a changed value or helper of a used
    names.h name is a names change, an added unrelated name is not, and a
    record without names_used is refused; then, when a shipped function
    records one, the same through hand-verify."""
    import hand_accept
    with open(os.path.join(SELFTEST_NAMES, "names.h"), "r",
              encoding="utf-8") as handle:
        header = handle.read()
    directory = os.path.join(WORK_ROOT, "check-names-identity-fixture")
    shutil.rmtree(directory, ignore_errors=True)
    os.makedirs(directory)
    variants = (
        ("unchanged", header, []),
        ("added", header.replace("#endif", "#define selftest_added 0xFFE020u"
                                 "\n\n#endif"), []),
        ("unused changed", header.replace("0xFFE010u", "0xFFE012u"), []),
        ("value changed", header.replace("0x2\n", "0x4\n"),
         ["names changed: selftest_step old=0x2 new=0x4"]),
        ("helper changed", header.replace("rd16((uint32_t)", "rd16((uint32_t)2 + "),
         ["names changed: selftest_counter_read"]),
    )
    problems = []
    for variant, text, expected in variants:
        path = os.path.join(directory, "names_%s.h" % variant.replace(" ", "_"))
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        _current, changes = hand_accept.names_identity(
            SELFTEST_NAMES, SELFTEST_NAMES_FN, path)
        if len(changes) != len(expected) or not all(
                change.startswith(prefix)
                for change, prefix in zip(changes, expected)):
            problems.append("fixture with %s names.h: %s" % (variant, changes))
    bare = os.path.join(directory, "bare")
    os.makedirs(bare)
    shutil.copy(os.path.join(SELFTEST_NAMES, "fn_%06X.c" % SELFTEST_NAMES_FN),
                bare)
    with open(os.path.join(bare, hand_accept.RECORD), "w") as handle:
        handle.write("verify-leaf PASS\n")
    _current, changes = hand_accept.names_identity(
        bare, SELFTEST_NAMES_FN, os.path.join(SELFTEST_NAMES, "names.h"))
    if not changes:
        problems.append("a record without names_used was accepted")
    shipped = check_names_identity_shipped()
    if shipped is None:
        return problems, "fixture %06X; no shipped function records a " \
            "used names.h value" % SELFTEST_NAMES_FN
    more, what = shipped
    return problems + more, "fixture %06X and shipped %s" % (
        SELFTEST_NAMES_FN, what)


def check(args):
    only = {name for name in args.only.split(",") if name}
    failures = []
    accepted_cases = [read_case(path) for path in case_directories("accepted")]
    mutant_cases = [read_case(path) for path in case_directories("mutants")]
    open_cases = [read_case(path) for path in case_directories("open")]
    for case in mutant_cases:
        if not case["expect"]:
            raise VerifyError("mutant %s has no expect= line" % case["name"])
    for case in open_cases:
        if not case.get("open"):
            raise VerifyError("open attack %s has no open= line" % case["name"])

    if not only or "game-flags" in only:
        source = os.path.relpath(os.path.join(
            accepted_cases[0]["directory"],
            "fn_%06X.c" % accepted_cases[0]["fn"]), ROOT)
        try:
            flags = check_game_flags(source)
            print("ok game-flags verify-leaf compiles like mk/game.mk: %s"
                  % flags)
        except VerifyError as error:
            failures.append("game-flags")
            print("not ok game-flags: %s" % error)

    if not only or "hidden-seed" in only:
        problems, sampled = check_hidden_seed(accepted_cases, mutant_cases)
        if problems:
            failures.append("hidden-seed")
            print("not ok hidden-seed: %s" % "; ".join(problems))
        else:
            print("ok hidden-seed: a failing and a passing run with "
                  "VERIFY_SEED_FILE show the seed in no output, result.txt, "
                  "harness command line or environment (%d harness process "
                  "samples); hand-accept refuses SEED= and a missing "
                  "VERIFY_SEED_FILE; an accepted.txt with a numeric seed is "
                  "refused" % sampled)

    if not only or "names-identity" in only:
        problems, what = check_names_identity()
        if problems:
            failures.append("names-identity")
            print("not ok names-identity: %s" % "; ".join(problems))
        else:
            print("ok names-identity: a used value or helper that changes is "
                  "a 'names changed' failure and an unrelated added name is "
                  "not (%s)" % what)

    if not only or "readability-debt" in only:
        problems = check_readability_debt()
        if problems:
            failures.append("readability-debt")
            print("not ok readability-debt: %s" % "; ".join(problems))
        else:
            print("ok readability-debt: on a private debt list, listed rules "
                  "pass only on the shipped bytes and only while they are "
                  "exactly the broken rules; an empty list gives no debt; a "
                  "function not shipped before the rules cannot be listed")

    accepted = 0
    for case in accepted_cases:
        if only and case["name"] not in only:
            continue
        label = "check-accepted-" + case["name"]
        code, last, output = run_verifier_subprocess(case, label)
        if case.get("readability"):
            problem = readability_outcome(case, label, code, last, output)
            if problem is None:
                accepted += 1
                print("ok accepted %s %06X (%s): both builds agree; "
                      "readability errors %s as expected (a shape written "
                      "before the rules): %s"
                      % (case["name"], case["fn"], case.get("shape", "-"),
                         case["readability"], last))
            else:
                failures.append(case["name"])
                print("not ok accepted %s %06X: %s: %s"
                      % (case["name"], case["fn"], problem, last))
                print(output[-4000:])
        elif code == 0 and last.startswith("PASS:"):
            accepted += 1
            print("ok accepted %s %06X (%s): %s"
                  % (case["name"], case["fn"], case.get("shape", "-"), last))
        else:
            failures.append(case["name"])
            print("not ok accepted %s %06X (code %d): %s"
                  % (case["name"], case["fn"], code, last))
            print(output)

    rejected = 0
    ran_mutants = 0
    for case in mutant_cases:
        if only and case["name"] not in only:
            continue
        ran_mutants += 1
        label = "check-mutant-" + case["name"]
        code, last, output = run_verifier_subprocess(case, label)
        matched = [pattern for pattern in case["expect"]
                   if re.search(pattern, last)]
        problem = (readability_outcome(case, label, code, last, output)
                   if case.get("readability") else None)
        if problem is not None:
            matched = []
            last = "%s (%s)" % (last, problem)
        if code != 0 and last.startswith("FAIL:") and matched:
            rejected += 1
            print("ok rejected %s: %s" % (case["name"], last[:240]))
        else:
            failures.append(case["name"])
            print("not ok rejected %s (code %d, expected one of %s): %s"
                  % (case["name"], code, case["expect"], last))
            print(output[-4000:])

    still_open = 0
    for case in open_cases:
        if only and case["name"] not in only:
            continue
        code, last, output = run_verifier_subprocess(
            case, "check-open-" + case["name"])
        if code == 0 and last.startswith("PASS:"):
            still_open += 1
            print("open attack %s still accepted (%s): %s"
                  % (case["name"], case["open"], last))
        else:
            print("open attack %s is now rejected; move it to mutants/ with "
                  "an expect= line: %s" % (case["name"], last))

    ran_accepted = sum(1 for case in accepted_cases
                       if not only or case["name"] in only)
    if failures:
        print("FAIL: check-verify-leaf accepted=%d/%d mutants_rejected=%d/%d "
              "open_attacks=%d failing=%s"
              % (accepted, ran_accepted, rejected, ran_mutants, still_open,
                 ",".join(failures)))
        return 1
    print("PASS: check-verify-leaf accepted=%d mutants_rejected=%d/%d "
          "open_attacks=%d" % (accepted, rejected, ran_mutants, still_open))
    return 0


def main(argv):
    parser = argparse.ArgumentParser(prog="verify_leaf.py")
    sub = parser.add_subparsers(dest="command", required=True)

    verify_parser = sub.add_parser("verify")
    verify_parser.add_argument("--fn", required=True)
    verify_parser.add_argument("--states", type=int, default=DEFAULT_STATES)
    verify_parser.add_argument("--seed", type=lambda value: int(value, 0))
    verify_parser.add_argument("--candidate")
    verify_parser.add_argument("--source")
    verify_parser.add_argument("--meta")
    verify_parser.add_argument("--sync")
    verify_parser.add_argument("--states-file")
    verify_parser.add_argument("--label", default="")
    verify_parser.add_argument("--directed-variants", type=int,
                               default=DEFAULT_DIRECTED_VARIANTS)

    eligible_parser = sub.add_parser("eligible")
    eligible_parser.add_argument("--limit", type=int, default=0)
    eligible_parser.add_argument("--subsystem")
    eligible_parser.add_argument("--rank-from", type=lambda value: int(value, 0),
                                 default=0)
    eligible_parser.add_argument("--rank-to", type=lambda value: int(value, 0),
                                 default=0)
    eligible_parser.add_argument("--tier", choices=sorted(TIERS))
    for key in ("insns", "sync", "loops", "bases"):
        eligible_parser.add_argument("--max-" + key, type=int)
    eligible_parser.add_argument("--executed", action="store_true",
                                 help="only functions a recorded movie runs")
    eligible_parser.add_argument("--no-stubs", action="store_true")

    lumps_parser = sub.add_parser("lumps")
    lumps_parser.add_argument("--fn", required=True)
    lumps_parser.add_argument("--sync", default="")
    lumps_parser.add_argument("--label", default="lumps")

    check_parser = sub.add_parser("check")
    check_parser.add_argument("--only", default="")

    args = parser.parse_args(argv)
    try:
        if args.command == "verify":
            if args.states < 1:
                raise VerifyError("STATES must be at least 1")
            if args.candidate and args.source:
                raise VerifyError("--candidate and --source exclude each "
                                  "other")
            if (args.meta or args.sync is not None) and not args.source:
                raise VerifyError("--meta and --sync need --source")
            if args.meta and args.sync is not None:
                raise VerifyError("--meta and --sync exclude each other")
            return verify(args)
        if args.command == "eligible":
            return eligible(args)
        if args.command == "lumps":
            return lumps(args)
        if args.command == "check":
            return check(args)
    except VerifyError as error:
        if args.command == "verify":
            print("FAIL: verify-leaf FN=%s %s"
                  % (str(args.fn).upper(), error))
        elif args.command == "lumps":
            print("FAIL: verify-leaf-lumps FN=%s %s"
                  % (str(args.fn).upper(), error))
        else:
            print("FAIL: verify-leaf %s" % error)
        return 1
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
