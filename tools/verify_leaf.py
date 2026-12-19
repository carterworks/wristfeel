#!/usr/bin/env python3
"""verify-leaf: accept a hand-written leaf replacement against its translation.

A leaf replacement is a function that makes no call, whose exits are `rts`,
a direct jump or branch to another function's entry, or falling into the next
function, never writes SR and has no absolute operand outside ROM or RAM.  The
tool lints the candidate (raw and preprocessed), compiles it exactly as the
game does into objects whose sections and symbols it checks, builds a private
harness from the translated body and the candidate, runs both on
reproducible generated CPU and RAM states, and compares the whole CPU
structure and all of RAM at every declared sync point and at each exit.

    python3 tools/verify_leaf.py verify --fn 0C8A98 [--states N] [--seed N]
    python3 tools/verify_leaf.py verify --fn 0C8A98 --source PATH
        [--meta PATH | --sync A,B] [--states-file PATH]
    python3 tools/verify_leaf.py eligible [--limit N] [--subsystem NAME]
    python3 tools/verify_leaf.py lumps --fn 0C8A98 [--sync A,B]
    python3 tools/verify_leaf.py check
"""

import argparse
import glob
import hashlib
import json
import os
import random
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

from m68k.decode import CC_NAMES, decode, format_insn
from m68k.emit import supported
from m68k.families import load_families
import verify_loops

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
ALLOWED_DIVIDE_TRAP = frozenset({"m68k_divide_by_zero"})
ALLOWED_M68K = frozenset({"m68k_rts", "m68k_get_sr", "m68k_get_ccr",
                          "m68k_refresh_skip", "m68k_muls_extra_cycles",
                          "m68k_mulu_extra_cycles", "m68k_divu_cycles",
                          "m68k_divs_cycles"}) | ALLOWED_DIVIDE_TRAP
ALLOWED_M68K_PREFIXES = ("m68k_flags_", "m68k_cc_")
ALLOWED_JUMP_OUT = frozenset({"m68k_jump_to"})
EXPANDED_ONLY = frozenset({"m68k_sync_point", "m68k_charge"})
CPU_VISIBLE_FIELDS = frozenset({"d", "a", "x", "n", "z", "v", "c"})

COMPILER_RUNTIME = frozenset({"memset", "memcpy", "__stack_chk_fail"})
UNDEFINED_GAME = frozenset({
    "m68k_sync", "m68k_jump", "m68k_trap", "rom", "rom_size", "ram",
    "io_read8", "io_read16", "io_write8", "io_write16",
}) | COMPILER_RUNTIME
UNDEFINED_GAME_TRACE = UNDEFINED_GAME | {"m68k_trace"}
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


_FUNCTION_TABLE_CACHE = {}


def function_table_entries():
    """Function entry addresses the generated function table holds."""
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


_RECOVERED_JUMP_CACHE = {}


def recovered_jump_targets():
    """Target sets of recovered jump tables, keyed by jump-table site."""
    path = os.path.join(ROOT, "build", "analysis", "callgraph.json")
    key = os.path.abspath(path)
    cached = _RECOVERED_JUMP_CACHE.get(key)
    if cached is not None:
        return cached
    targets = {}
    try:
        with open(path, "r", encoding="utf-8") as handle:
            graph = json.load(handle)
    except (OSError, ValueError):
        graph = {"edges": []}
    for edge in graph.get("edges", []):
        if edge.get("kind") != "jump-table":
            continue
        for site in edge.get("sites", []):
            targets.setdefault(site, set()).add(edge["to"])
    result = {site: frozenset(values) for site, values in targets.items()}
    _RECOVERED_JUMP_CACHE[key] = result
    return result

_JUMP_TABLE_BASES_CACHE = {}


def jump_table_bases(site):
    path = os.path.join(ROOT, "build", "analysis", "callgraph.json")
    key = os.path.abspath(path)
    cached = _JUMP_TABLE_BASES_CACHE.get(key)
    if cached is None:
        bases = {}
        try:
            with open(path, "r", encoding="utf-8") as handle:
                graph = json.load(handle)
        except (OSError, ValueError):
            graph = {"tables": []}
        for table in graph.get("tables", []):
            for entry in table.get("sites", []):
                bases.setdefault(entry.get("site"), set()).add(table["base"])
        cached = {site: frozenset(values) for site, values in bases.items()}
        _JUMP_TABLE_BASES_CACHE[key] = cached
    return cached.get(site, frozenset())


class E:
    __slots__ = ('fn', 'vars', 'bits', 'kind', 'args')
    def __init__(self, fn, vars=frozenset(), bits=0xFFFFFFFF, kind=None, args=()):
        self.fn = fn
        self.vars = vars
        self.bits = bits
        self.kind = kind
        self.args = args
    def ev(self, env):
        return self.fn(env)
    def __repr__(self):
        return 'E(%s)' % ','.join(sorted('%s:%d' % (str(k), b) for k, b in self.vars))

def C(value):
    value &= 0xFFFFFFFF
    return E(lambda env, value=value: value, frozenset(), value)

def V(name, bits):
    mask = (1 << bits) - 1
    return E(lambda env, name=name, mask=mask: env.get(name, 0) & mask,
             frozenset([(name, bits)]), mask)

ZERO = C(0)
ONE = C(1)

def binop(a, b, fn, kind=None, bits=None):
    if not a.vars and not b.vars:
        return C(fn(a.ev({}), b.ev({})))
    if bits is None:
        bits = 0xFFFFFFFF
    return E(lambda env, a=a, b=b, fn=fn: fn(a.ev(env), b.ev(env)),
             a.vars | b.vars, bits, kind, (a, b))

def unop(a, fn, bits=None):
    if not a.vars:
        return C(fn(a.ev({})))
    if bits is None:
        bits = 0xFFFFFFFF
    return E(lambda env, a=a, fn=fn: fn(a.ev(env)), a.vars, bits)

def mask_bits(e, m):
    m &= 0xFFFFFFFF
    if m == 0xFFFFFFFF:
        return e
    if not e.vars:
        return C(e.ev({}) & m)
    if (e.bits & ~m) == 0:
        return e
    if (e.bits & m) == 0:
        return C(0)
    if e.kind == 'or':
        a = mask_bits(e.args[0], m)
        b = mask_bits(e.args[1], m)
        return or_node(a, b)
    if e.kind == 'shl' and not e.args[1].vars:
        c = e.args[1].ev({})
        inner = mask_bits(e.args[0], (m >> c) & 0xFFFFFFFF) if c < 32 else C(0)
        if not inner.vars:
            return C((inner.ev({}) << c) & m)
        return shl_node(inner, c, m)
    if e.kind == 'and' and not e.args[1].vars:
        c = e.args[1].ev({})
        return mask_bits(e.args[0], m & c)
    if e.kind in ('add', 'sub') and (m & (m + 1)) == 0:
        a = mask_bits(e.args[0], m)
        b = mask_bits(e.args[1], m)
        return add_node(a, b, m) if e.kind == 'add' else binop(a, b, lambda x, y: (x - y) & m, 'sub', m)
    # fallback AND with mask; bits = possible bits intersect
    return E(lambda env, e=e, m=m: e.ev(env) & m, e.vars,
             e.bits & m, 'and', (e, C(m)))

def or_node(a, b):
    if not a.vars and a.ev({}) == 0: return b
    if not b.vars and b.ev({}) == 0: return a
    if not a.vars and not b.vars: return C(a.ev({}) | b.ev({}))
    return binop(a, b, lambda x, y: (x | y) & 0xFFFFFFFF, 'or', a.bits | b.bits)

def shl_node(a, c, m=0xFFFFFFFF):
    if not a.vars:
        return C((a.ev({}) << c) & m & 0xFFFFFFFF)
    return binop(a, C(c), lambda x, y: (x << y) & 0xFFFFFFFF, 'shl',
                 (a.bits << c) & 0xFFFFFFFF)

def shr_node(a, c):
    if not a.vars:
        return C(a.ev({}) >> c)
    return binop(a, C(c), lambda x, y: x >> y, 'shr', a.bits >> c)

def add_node(a, b, m=0xFFFFFFFF):
    if not a.vars and not b.vars:
        return C((a.ev({}) + b.ev({})) & m)
    bits = 0xFFFFFFFF if (a.bits | b.bits) & m else 0
    return binop(a, b, lambda x, y: (x + y) & m, 'add', bits)

def mask_size(size):
    return {1: 0xFF, 2: 0xFFFF, 4: 0xFFFFFFFF}[size]

def low(e, size):
    return mask_bits(e, mask_size(size))

def signed_val(e, size):
    bits = size * 8
    sign = 1 << (bits - 1)
    m = (1 << bits) - 1
    x = mask_bits(e, m)
    if not x.vars:
        v = x.ev({})
        return C(v - (1 << bits) if v & sign else v)
    return E(lambda env, x=x, sign=sign, bits=bits, m=m: ((x.ev(env) & m) - (1 << bits)) if (x.ev(env) & sign) else (x.ev(env) & m),
             x.vars, 0xFFFFFFFF, 'sext')

def add_nodes(a, b, size):
    m = mask_size(size)
    return add_node(a, b, m)

def sub_nodes(a, b, size):
    m = mask_size(size)
    return binop(a, b, lambda x, y, m=m: (x - y) & m, 'sub', 0xFFFFFFFF)

class SolverUnsupported(Exception):
    pass

class PathInvalid(Exception):
    pass

def rom_byte(rom, addr):
    addr &= 0xFFFFFF
    return rom[addr] if addr < len(rom) else 0xFF

def rom_node(rom, addr_e, size):
    def read(env, addr_e=addr_e, size=size):
        addr = addr_e.ev(env) & 0xFFFFFF
        if addr < 0x200000:
            val = 0
            for i in range(size):
                val = (val << 8) | rom_byte(rom, addr + i)
            return val
        # RAM dynamic read unsupported for now
        raise SolverUnsupported('dynamic read at %06X' % addr)
    if not addr_e.vars:
        try:
            val = read({})
        except SolverUnsupported:
            raise PathInvalid()
        return C(val)
    return E(read, addr_e.vars)

class PathExec:
    def __init__(self, info, rom, path):
        self.info = info
        self.rom = rom
        self.path = path
        self.regs = {}
        self.used_a = set()
        self.written_a = set()
        self.mem = {}  # written bytes on path: offset -> E (0..255)
        self.fixed_ram = {}  # offset -> byte value fixed for initial state
        self.conds = []
        self.pointer_serial = 0
        self.dyn_serial = 0
        self.dynamic_reads = {}
        self.used_ram_offsets = self.scan_abs_offsets()
        for i in range(8):
            self.regs[('d', i)] = V(('d', i), 32)
        for i in range(8):
            self.regs[('a', i)] = C(0x00FF0000 | (0x1000 + i * 0x1000))
        # flags initial variables
        self.flags = {k: V(('flag', k), 1) for k in 'NZVC'}
        self.flags['X'] = C(0)

    def scan_abs_offsets(self):
        used = set()
        for a in self.info.addresses:
            ins = self.info.insns[a]
            for op in (ins.src, ins.dst):
                if op is not None and op.mode in ('absw', 'absl'):
                    val = op.value & 0xFFFFFF
                    if val >= 0xE00000:
                        off = val & 0xFFFF
                        for i in range(-4, 8):
                            used.add((off + i) & 0xFFFF)
        for i in range(8):
            base = 0x1000 + i * 0x1000
            for j in range(-4, 0x60):
                used.add((base + j) & 0xFFFF)
        return used

    def choose_scratch(self):
        t = 0x8800 + self.pointer_serial * 0x400
        self.pointer_serial += 1
        while t + 0x100 < 0xE000 and any(((t + d) & 0xFFFF) in self.used_ram_offsets for d in range(0, 0x80, 2)):
            t += 0x400
        if t + 0x80 >= 0xE000:
            raise SolverUnsupported('no scratch RAM')
        for d in range(0, 0x80):
            self.used_ram_offsets.add((t + d) & 0xFFFF)
        return t

    def read_mem(self, addr_e, size, allow_dynamic_ram=False):
        if not addr_e.vars:
            addr = addr_e.ev({}) & 0xFFFFFF
            if addr < 0x400000:
                return rom_node(self.rom, addr_e, size)
            if addr >= 0xE00000:
                off = addr & 0xFFFF
                if (addr & 1) and size > 1:
                    raise PathInvalid()
                val = C(0)
                parts = []
                for i in range(size):
                    o = (off + i) & 0xFFFF
                    b = self.mem.get(o)
                    if b is None:
                        b = V(('ram', o), 8)
                    parts.append(b)
                # combine
                res = parts[0]
                for p in parts[1:]:
                    res = or_node(shl_node(res, 8), p)
                return res
            raise PathInvalid()
        # symbolic address: ROM table or dynamic RAM read
        base_addr = addr_e.ev({n: 0 for n, _b in addr_e.vars}) & 0xFFFFFF
        if base_addr >= 0xE00000:
            parts = []
            for i in range(size):
                self.dyn_serial += 1
                name = ('dynram', self.dyn_serial, i)
                parts.append(V(name, 8))
                self.dynamic_reads[name] = (addr_e, i, size)
            res = parts[0]
            for p in parts[1:]:
                res = or_node(shl_node(res, 8), p)
            return res
        if base_addr < 0x400000:
            return rom_node(self.rom, addr_e, size)
        raise PathInvalid()

    def write_mem(self, addr_e, size, value):
        if addr_e.vars:
            # dynamic RAM write: ignore for now (record)
            self.dynamic_writes = getattr(self, 'dynamic_writes', 0) + 1
            return
        addr = addr_e.ev({}) & 0xFFFFFF
        if addr < 0x400000:
            raise PathInvalid()
        if addr < 0xE00000:
            raise PathInvalid()
        if (addr & 1) and size > 1:
            raise PathInvalid()
        off = addr & 0xFFFF
        if size == 1:
            vals = [low(value, 1)]
        elif size == 2:
            vals = [low(shr_node(value, 8), 1), low(value, 1)]
        else:
            vals = [low(shr_node(value, 24), 1),
                    low(shr_node(value, 16), 1),
                    low(shr_node(value, 8), 1), low(value, 1)]
        for i, val in enumerate(vals):
            self.mem[(off + i) & 0xFFFF] = val

    def mark_a_use(self, reg):
        # initial canonical value tracks only if regs still initial
        val = self.regs[('a', reg)]
        # heuristic: if current value is constant with low16 canonical base and matches initial
        base = 0x1000 + reg * 0x1000
        if not val.vars and (val.ev({}) & 0xFFFF) == base:
            self.used_a.add(reg)

    def ea_addr(self, op, size, write=False):
        mode = op.mode
        if mode == 'ind':
            self.mark_a_use(op.reg)
            return self.regs[('a', op.reg)]
        if mode == 'postinc':
            self.mark_a_use(op.reg)
            addr = self.regs[('a', op.reg)]
            step = 2 if (size == 1 and op.reg == 7) else size
            self.regs[('a', op.reg)] = add_node(addr, C(step))
            return addr
        if mode == 'predec':
            self.mark_a_use(op.reg)
            step = 2 if (size == 1 and op.reg == 7) else size
            addr = binop(self.regs[('a', op.reg)], C(step), lambda x, y: (x - y) & 0xFFFFFFFF)
            self.regs[('a', op.reg)] = addr
            return addr
        if mode == 'disp':
            self.mark_a_use(op.reg)
            return add_node(self.regs[('a', op.reg)], C(op.disp & 0xFFFFFFFF))
        if mode == 'index':
            self.mark_a_use(op.reg)
            base = self.regs[('a', op.reg)]
            xr = self.regs[('a' if op.xareg else 'd', op.xreg)]
            if op.xareg:
                self.mark_a_use(op.xreg)
            if not op.xlong:
                xr = signed_val(xr, 2)
                xr = xr
            term = add_node(add_node(base, C(op.disp & 0xFFFFFFFF)), xr)
            return term
        if mode == 'absw':
            val = op.value & 0xFFFFFFFF
            return C(val)
        if mode == 'absl':
            return C(op.value & 0xFFFFFFFF)
        if mode == 'pcdisp':
            return C(op.value & 0xFFFFFF)
        if mode == 'pcindex':
            base = C(op.value & 0xFFFFFF)
            xr = self.regs[('a' if op.xareg else 'd', op.xreg)]
            if op.xareg:
                self.mark_a_use(op.xreg)
            if not op.xlong:
                xr = signed_val(xr, 2)
            return mask_bits(add_node(base, xr), 0xFFFFFF)
        raise SolverUnsupported('ea mode %s' % mode)

    def read_operand(self, op, size):
        mode = op.mode
        if mode == 'imm':
            return C(op.value & mask_size(size))
        if mode == 'dreg':
            return low(self.regs[('d', op.reg)], size)
        if mode == 'areg':
            return low(self.regs[('a', op.reg)], size)
        if mode in ('ind', 'postinc', 'predec', 'disp', 'index', 'absw', 'absl', 'pcdisp', 'pcindex'):
            addr = self.ea_addr(op, size)
            return self.read_mem(addr, size)
        raise SolverUnsupported('read mode %s' % mode)

    def write_dreg(self, reg, size, value):
        old = self.regs[('d', reg)]
        if size == 4:
            self.regs[('d', reg)] = low(value, 4)
        elif size == 2:
            hi = mask_bits(old, 0xFFFF0000)
            lo = low(value, 2)
            self.regs[('d', reg)] = or_node(hi, lo)
        else:
            hi = mask_bits(old, 0xFFFFFF00)
            lo = low(value, 1)
            self.regs[('d', reg)] = or_node(hi, lo)

    def write_areg(self, reg, value, signext_size=None):
        self.written_a.add(reg)
        if signext_size == 2:
            se = binop(signed_val(value, 2), C(0xFFFFFFFF), lambda x, y: x & y)
            self.regs[('a', reg)] = se
        elif signext_size == 4:
            self.regs[('a', reg)] = low(value, 4)
        else:
            self.regs[('a', reg)] = low(value, 4)

    def write_operand(self, op, size, value, dreg_flags=True):
        mode = op.mode
        if mode == 'dreg':
            self.write_dreg(op.reg, size, value)
        elif mode == 'areg':
            self.write_areg(op.reg, value)
        elif mode in ('ind', 'postinc', 'predec', 'disp', 'index', 'absw', 'absl'):
            addr = self.ea_addr(op, size, write=True)
            self.write_mem(addr, size, value)
        else:
            raise SolverUnsupported('write mode %s' % mode)

    def set_nz(self, value, size):
        m = mask_size(size)
        bits = size * 8
        v = low(value, size)
        self.flags['Z'] = unop(binop(v, C(m), lambda x, y: 1 if (x & y) == 0 else 0), lambda x: x)
        self.flags['N'] = unop(binop(v, C(1 << (bits - 1)), lambda x, y: 1 if (x & y) else 0), lambda x: x)
        self.flags['V'] = C(0)
        self.flags['C'] = C(0)

    def set_logic(self, value, size):
        self.set_nz(value, size)

    def add_flags(self, a, b, result, size):
        m = mask_size(size)
        bits = size * 8
        sign = 1 << (bits - 1)
        # compute C/V with ints masked
        def fn(av, bv):
            a = av & m; b = bv & m; r = (a + b) & m
            carry = 1 if a + b > m else 0
            overflow = 1 if ((~(a ^ b) & (a ^ r) & sign) != 0) else 0
            return carry, overflow
        # node pair via special combined
        def carry(env): return fn(a.ev(env), b.ev(env))[0]
        def over(env): return fn(a.ev(env), b.ev(env))[1]
        vars_ = a.vars | b.vars
        self.flags['C'] = E(carry, vars_)
        self.flags['V'] = E(over, vars_)
        r = low(result, size)
        self.flags['Z'] = E(lambda env: 1 if r.ev(env) == 0 else 0, r.vars)
        self.flags['N'] = E(lambda env: 1 if (r.ev(env) & sign) else 0, r.vars)

    def sub_flags(self, a, b, result, size):
        m = mask_size(size); bits = size * 8; sign = 1 << (bits - 1)
        def fn(av, bv):
            a = av & m; b = bv & m; r = (a - b) & m
            borrow = 1 if a < b else 0
            overflow = 1 if (((a ^ b) & (a ^ r) & sign) != 0) else 0
            return borrow, overflow
        vars_ = a.vars | b.vars
        self.flags['C'] = E(lambda env: fn(a.ev(env), b.ev(env))[0], vars_)
        self.flags['V'] = E(lambda env: fn(a.ev(env), b.ev(env))[1], vars_)
        r = low(result, size)
        self.flags['Z'] = E(lambda env: 1 if r.ev(env) == 0 else 0, r.vars)
        self.flags['N'] = E(lambda env: 1 if (r.ev(env) & sign) else 0, r.vars)

    def branch_cond(self, cond):
        name = CC_NAMES[cond]
        N, Z, V, Cc = self.flags['N'], self.flags['Z'], self.flags['V'], self.flags['C']
        if name == 't': return C(1)
        if name == 'f': return C(0)
        if name == 'hi': return binop(binop(Z, C(1), lambda z, _: z ^ 1), binop(Cc, C(1), lambda c, _: c ^ 1), lambda a, b: a & b)
        if name == 'ls': return binop(Z, Cc, lambda z, c: z | c)
        if name == 'cc': return binop(Cc, C(1), lambda c, _: c ^ 1)
        if name == 'cs': return Cc
        if name == 'ne': return binop(Z, C(1), lambda z, _: z ^ 1)
        if name == 'eq': return Z
        if name == 'vc': return binop(V, C(1), lambda v, _: v ^ 1)
        if name == 'vs': return V
        if name == 'pl': return binop(N, C(1), lambda n, _: n ^ 1)
        if name == 'mi': return N
        if name == 'ge': return binop(N, V, lambda n, v: 1 if n == v else 0)
        if name == 'lt': return binop(N, V, lambda n, v: 1 if n != v else 0)
        if name == 'gt': return binop(binop(Z, C(1), lambda z, _: z ^ 1), binop(N, V, lambda n, v: 1 if n == v else 0), lambda a, b: a & b)
        if name == 'le': return binop(Z, binop(N, V, lambda n, v: 1 if n != v else 0), lambda a, b: a | b)
        raise SolverUnsupported('cond %s' % name)

    def step(self, ins, next_addr=None):
        op = ins.op; size = ins.size if ins.size in (1, 2, 4) else 2
        src = ins.src; dst = ins.dst
        if op == 'moveq':
            val = C((ins.src.value & 0xFF) if ins.src.value & 0x80 == 0 else ((ins.src.value & 0xFF) | 0xFFFFFF00))
            # actually sign extend 8 -> 32
            imm = ins.src.value & 0xFF
            if imm & 0x80: imm = imm | 0xFFFFFF00
            val = C(imm)
            self.write_dreg(dst.reg, 4, val)
            self.set_nz(val, 4)
            return
        if op == 'movea':
            val = self.read_operand(src, size)
            # pointer load special handling for memory sources
            if src.mode in ('disp', 'ind', 'index', 'absw', 'absl') and self.reads_initial_ram(src, size):
                off = self.resolve_addr_const(src, size)
                if off is not None and not src.mode in ('pcindex', 'pcdisp'):
                    # choose pointer if initial RAM
                    o = off & 0xFFFF
                    if o not in self.mem:
                        t = self.choose_scratch()
                        if size == 2:
                            pval = t
                            if t < 0x8000: raise SolverUnsupported('scratch below 0x8000')
                            full = 0xFFFF0000 | t
                        else:
                            pval = 0x00FF0000 | t
                            full = pval
                        for i in range(size):
                            byte = (pval >> (8 * (size - 1 - i))) & 0xFF
                            self.mem[(o + i) & 0xFFFF] = C(byte)
                            self.fixed_ram[(o + i) & 0xFFFF] = byte
                        self.write_areg(dst.reg, C(full), None)
                        return
            self.write_areg(dst.reg, val, size if size == 2 else 4)
            return
        if op == 'lea':
            addr = self.ea_addr(src, 4)
            self.write_areg(dst.reg, addr, 4)
            return
        if op == 'move':
            val = self.read_operand(src, size)
            # if move to areg? no
            self.write_operand(dst, size, val)
            self.set_nz(val, size)
            return
        if op == 'move_from_sr': raise SolverUnsupported(op)
        if op == 'add':
            if dst.mode == 'dreg' and src.mode == 'dreg':
                a = self.read_operand(src, size); b = self.read_operand(dst, size)
                r = add_nodes(a, b, size)
                self.write_dreg(dst.reg, size, r)
                self.add_flags(a, b, r, size)
            elif dst.mode == 'dreg':
                a = self.read_operand(src, size); b = self.read_operand(dst, size)
                r = add_nodes(a, b, size)
                self.write_dreg(dst.reg, size, r)
                self.add_flags(a, b, r, size)
            elif dst.mode in ('disp','ind','absw','absl','index'):
                a = self.read_operand(src, size); b = self.read_operand(dst, size)
                r = add_nodes(a, b, size)
                self.write_operand(dst, size, r)
                self.add_flags(a, b, r, size)
            else: raise SolverUnsupported('add dst %s' % dst.mode)
            return
        if op in ('adda',):
            a = self.read_operand(src, size)
            if size == 2:
                a = binop(signed_val(a,2), C(0xFFFFFFFF), lambda x,y:x&y)
            r = binop(self.regs[('a', dst.reg)], a, lambda x,y:(x+y)&0xFFFFFFFF)
            self.write_areg(dst.reg, r)
            return
        if op in ('addq','addi'):
            v = C(ins.src.value & mask_size(size))
            if dst.mode == 'dreg':
                old = self.read_operand(dst, size)
                r = add_nodes(old, v, size)
                self.write_dreg(dst.reg, size, r)
                self.add_flags(old, v, r, size)
            elif dst.mode in ('disp','ind','absw','absl','index','areg'):
                if dst.mode == 'areg':
                    r = binop(self.regs[('a', dst.reg)], v, lambda x,y:(x+y)&0xFFFFFFFF)
                    self.write_areg(dst.reg, r)
                else:
                    old = self.read_operand(dst, size)
                    r = add_nodes(old, v, size)
                    self.write_operand(dst, size, r)
                    self.add_flags(old, v, r, size)
            else: raise SolverUnsupported('addq dst %s' % dst.mode)
            return
        if op in ('subq','subi'):
            v = C(ins.src.value & mask_size(size))
            if dst.mode == 'dreg':
                old = self.read_operand(dst, size)
                r = sub_nodes(old, v, size)
                self.write_dreg(dst.reg, size, r)
                self.sub_flags(old, v, r, size)
            elif dst.mode in ('disp','ind','absw','absl','index'):
                old = self.read_operand(dst, size)
                r = sub_nodes(old, v, size)
                self.write_operand(dst, size, r)
                self.sub_flags(old, v, r, size)
            else: raise SolverUnsupported('subq dst %s' % dst.mode)
            return
        if op == 'andi':
            m = ins.src.value & mask_size(size)
            old = self.read_operand(dst, size)
            r = mask_bits(old, m)
            if dst.mode == 'dreg': self.write_dreg(dst.reg, size, r)
            else: self.write_operand(dst, size, r)
            self.set_logic(r, size)
            return
        if op == 'and':
            a = self.read_operand(src, size); b = self.read_operand(dst, size)
            r = binop(a, b, lambda x,y:x&y)
            if dst.mode == 'dreg': self.write_dreg(dst.reg, size, r)
            else: self.write_operand(dst, size, r)
            self.set_logic(r, size)
            return
        if op == 'ori':
            v = C(ins.src.value & mask_size(size))
            old = self.read_operand(dst, size); r = binop(old, v, lambda x,y:x|y)
            if dst.mode == 'dreg': self.write_dreg(dst.reg, size, r)
            else: self.write_operand(dst, size, r)
            self.set_logic(r, size)
            return
        if op == 'eor':
            a = self.read_operand(src, size); b = self.read_operand(dst, size)
            r = binop(a, b, lambda x,y:x^y)
            if dst.mode == 'dreg': self.write_dreg(dst.reg, size, r)
            else: self.write_operand(dst, size, r)
            self.set_logic(r, size)
            return
        if op in ('lsl','lsr','asl','asr','rol','ror'):
            count = ins.src.value if ins.src is not None and ins.src.mode == 'imm' else None
            if count is None: raise SolverUnsupported('shift count')
            old = self.read_operand(dst, size)
            bits = size * 8; m = mask_size(size)
            if op == 'lsl':
                r = mask_bits(shl_node(old, count), m)
                self.flags['C'] = C((0)) if not old.vars else E(lambda env,old=old,c=count,m=m: (old.ev(env) >> (bits-c)) & 1 if c>0 and c<=bits else 0, old.vars)
            elif op == 'lsr':
                r = shr_node(old, count)
                self.flags['C'] = C(0) if not old.vars else E(lambda env,old=old,c=count: (old.ev(env) >> (c-1)) & 1 if c>0 else 0, old.vars)
            elif op in ('rol','ror'):
                def rot(x, c, op=op, bits=bits, m=m):
                    c %= bits
                    if c == 0: return x & m
                    x &= m
                    if op == 'rol': return ((x << c) | (x >> (bits - c))) & m
                    return ((x >> c) | (x << (bits - c))) & m
                r = binop(old, C(count), rot)
                self.flags['C'] = C(0)
            else:
                raise SolverUnsupported(op)
            if dst.mode == 'dreg': self.write_dreg(dst.reg, size, r)
            else: self.write_operand(dst, size, r)
            self.set_nz(r, size)
            return
        if op == 'swap':
            old = self.regs[('d', dst.reg)]
            def sw(x): return ((x & 0xFFFF) << 16) | ((x >> 16) & 0xFFFF)
            r = unop(old, sw)
            self.regs[('d', dst.reg)] = r
            self.set_nz(r, 4)
            return
        if op == 'divu':
            a = self.regs[('d', dst.reg)]
            div = ins.src.value & 0xFFFF if ins.src is not None and ins.src.mode == 'imm' else None
            if div is None: raise SolverUnsupported('divu src')
            def dv(x, div=div):
                x &= 0xFFFFFFFF
                q = (x // div) & 0xFFFF
                rem = (x % div) & 0xFFFF
                return (rem << 16) | q
            r = unop(a, dv)
            self.regs[('d', dst.reg)] = r
            self.set_logic(r, 4)
            return
        if op == 'tst':
            val = self.read_operand(dst, size)
            self.set_nz(val, size)
            return
        if op == 'cmpi':
            a = C(ins.src.value & mask_size(size))
            b = self.read_operand(dst, size)
            r = sub_nodes(b, a, size)
            self.sub_flags(b, a, r, size)
            return
        if op == 'cmp':
            a = self.read_operand(src, size); b = self.read_operand(dst, size)
            r = sub_nodes(b, a, size)
            self.sub_flags(b, a, r, size)
            return
        if op in ('bset','bclr','btst'):
            # bit operand imm or dreg bit number
            if src.mode == 'imm':
                bitn = src.value & 0x1F if size == 4 else (src.value & 7 if size == 1 else src.value & 15)
                bit_e = C(bitn)
            elif src.mode == 'dreg':
                bit_e = low(self.regs[('d', src.reg)], 4)
                bit_e = binop(bit_e, C(31 if dst.mode == 'dreg' and size == 4 else 7), lambda x,y: x & y)
            else: raise SolverUnsupported('bit src')
            if dst.mode == 'dreg':
                old = self.regs[('d', dst.reg)] if size == 4 else self.read_operand(dst, size)
            else:
                old = self.read_operand(dst, size)
            bitmask = E(lambda env, bit_e=bit_e, bits=(32 if size==4 else size*8): 1 << (bit_e.ev(env) % bits), bit_e.vars)
            m = mask_size(size)
            oldbit = binop(old, bitmask, lambda x,b: (x & b) & 0xFF if False else (1 if (x & b) else 0))
            # Z = oldbit == 0
            self.flags['Z'] = E(lambda env, ob=oldbit: 1 if ob.ev(env) == 0 else 0, oldbit.vars)
            if op == 'btst':
                return
            if op == 'bset':
                new = binop(old, bitmask, lambda x,b,m=m: (x | b) & m)
            else:
                notb = unop(bitmask, lambda b: (~b) & 0xFFFFFFFF)
                new = binop(old, notb, lambda x,b,m=m: (x & b) & m)
            if dst.mode == 'dreg':
                if size == 4: self.regs[('d', dst.reg)] = new
                else: self.write_dreg(dst.reg, size, new)
            else:
                self.write_operand(dst, size, new)
            return
        if op == 'bra':
            return
        if op == 'bcc':
            cond = self.branch_cond(ins.cond)
            if next_addr is not None and next_addr != (ins.target & 0xFFFFFF):
                cond = E(lambda env, c=cond: 1 if c.ev(env) == 0 else 0, cond.vars)
            self.conds.append(cond)
            return
        if op == 'rts':
            raise PathInvalid()
        if op == 'jmp':
            # should be site handled outside
            return
        raise SolverUnsupported('op %s %s' % (op, format_insn(ins)))

    def resolve_addr_const(self, op, size):
        try:
            e = self.ea_addr(op, size)
        except Exception:
            return None
        if not e.vars:
            return e.ev({}) & 0xFFFFFF
        return None

    def reads_initial_ram(self, op, size):
        off = self.resolve_addr_const(op, size)
        if off is None: return False
        if not (off >= 0xE00000): return False
        lo = off & 0xFFFF
        return all(((lo + i) & 0xFFFF) not in self.mem for i in range(size))

    def eval_site_target(self, site):
        ins = self.info.insns[site]
        src = ins.src
        if src.mode == 'pcindex':
            base = C(src.value & 0xFFFFFF)
            xr = self.regs[('a' if src.xareg else 'd', src.xreg)]
            if src.xareg: self.mark_a_use(src.xreg)
            if not src.xlong:
                xr = binop(signed_val(xr, 2), C(0xFFFFFFFF), lambda x,y:x&y)
            return binop(base, xr, lambda x,y:(x+y)&0xFFFFFF)
        if src.mode == 'index':
            if src.reg not in self.written_a:
                base = V(('abase', src.reg, site), 32)
                self.used_a.discard(src.reg)
            else:
                base = self.regs[('a', src.reg)]
                self.mark_a_use(src.reg)
            xr = self.regs[('a' if src.xareg else 'd', src.xreg)]
            if src.xareg: self.mark_a_use(src.xreg)
            if not src.xlong:
                xr = binop(signed_val(xr, 2), C(0xFFFFFFFF), lambda x,y:x&y)
            return binop(binop(base, C(src.disp & 0xFFFFFFFF), lambda x,y:(x+y)&0xFFFFFFFF), xr, lambda x,y:(x+y)&0xFFFFFF)
        if src.mode == 'ind':
            self.mark_a_use(src.reg)
            return binop(self.regs[('a', src.reg)], C(0xFFFFFF), lambda x,y:x&y)
        raise SolverUnsupported('site src %s' % src.mode)

def cfg_paths(info, site):
    S = set(info.addresses)
    entry = info.record['address']
    out = []
    def succ(a):
        i = info.insns[a]
        if a == site: return []
        if i.flow == 'next':
            n = a + i.length
            return [n if n in S else 'exit']
        if i.flow == 'cond':
            n = a + i.length; t = i.target & 0xFFFFFF
            return [t if t in S else 'exit', n if n in S else 'exit']
        if i.flow == 'jump':
            t = i.target & 0xFFFFFF
            return [t if t in S else 'exit']
        return ['exit']
    def dfs(a, path, seen):
        if a == 'exit': return
        if a == site:
            out.append(path + [a]); return
        if a in seen or len(out) > 20: return
        for n in succ(a):
            dfs(n, path + [a], seen | {a})
    dfs(entry, [], set())
    return out

def solve_path(info, rom, path, site, targets):
    ex = PathExec(info, rom, path)
    try:
        for idx, a in enumerate(path[:-1]):
            ex.step(info.insns[a], path[idx + 1])
        target_e = ex.eval_site_target(site)
    except (SolverUnsupported, PathInvalid) as err:
        return None, str(err), ex
    # collect variables
    varlist = {}
    for e in [target_e] + ex.conds:
        for name, bits in e.vars:
            if name not in varlist:
                varlist[name] = bits
    pinned = {}
    used_names = set(varlist)
    for _name, (addr_e, _i, _size) in getattr(ex, 'dynamic_reads', {}).items():
        for name, bits in addr_e.vars:
            if name not in used_names:
                pinned[name] = 0
                used_names.add(name)
                varlist[name] = bits
    # build domains
    def domain(name, bits):
        if name[0] in ('ram', 'dynram'): return list(range(256))
        if name[0] == 'd': return list(range(65536)) if bits == 32 else list(range(1 << bits))
        if name[0] == 'flag': return [0, 1]
        if name[0] == 'abase':
            return sorted(jump_table_bases(name[2]))
        return list(range(1 << min(bits, 16)))
    # order variables: target vars first, then condition vars
    tnames = []
    for name, bits in target_e.vars:
        if name not in tnames: tnames.append(name)
    cnames = [name for name in varlist if name not in tnames]
    # Try domains: cap enumerations
    total_t = 1
    for n in tnames:
        total_t *= len(domain(n, varlist[n]))
        if total_t > 2000000:
            return None, 'target domain product too large %d' % total_t, ex
    found = {t: None for t in targets}
    # enumerate target vars; assign condition vars later
    def check_conds(env, cnames):
        # simple DFS over condition-only vars with defaults; first try all zeros then backtracking
        for e in ex.conds:
            if not e.vars <= set(env): pass
        # backtracking with pruned candidate lists
        def bt(i, env):
            if i == len(cnames):
                return all(e.ev(env) != 0 for e in ex.conds)
            n = cnames[i]
            # candidate values: try 0, then all domain for bytes/flags, sampled for wide
            dom = domain(n, varlist[n])
            # prioritize values likely useful
            if len(dom) > 1024:
                # derive candidate values from constants? just try 0..255 and some special
                cand = list(range(256)) + [255, 256, 0x8000, 0xFFFF, 0xFFFFFFFF]
                cand = [x for x in cand if x < len(dom)]
                # for dregs try 0..1024 too
                if n[0] == 'd': cand = list(range(2048))
            else:
                cand = dom
            for val in cand:
                env2 = dict(env); env2[n] = val
                if bt(i+1, env2): return True
            return False
        # if no cond vars but cond may still have unassigned? all vars should be assigned
        return bt(0, env)
    def assign_all(env, names):
        if not names:
            return env if all(e.ev(env) != 0 for e in ex.conds) else None
        return None
    # Enumerate target vars via product; to keep fast, build list of ranges
    import itertools
    ranges = [domain(n, varlist[n]) for n in tnames]
    cond_names = set()
    for condition in ex.conds:
        for name, _bits in condition.vars:
            cond_names.add(name)
    if not tnames:
        # target constant
        if target_e.ev({}) in found:
            full_env = dict(pinned)
            ok = solve_condition_vars(ex, varlist, cnames, full_env, domain)
            if ok is not None:
                found[target_e.ev({})] = (ok, ex)
        return found, None, ex
    for combo in itertools.product(*ranges):
        env = {n: val for n, val in zip(tnames, combo)}
        try:
            tv = target_e.ev(env)
        except SolverUnsupported as err:
            return None, str(err), ex
        if tv not in found or found[tv] is not None:
            continue
        if not (cond_names <= set(env)):
            full_env = dict(pinned)
            full_env.update(env)
            ok = solve_condition_vars(ex, varlist, cnames, full_env, domain)
            if ok is not None:
                found[tv] = (ok, ex)
        elif all(e.ev(env) != 0 for e in ex.conds):
            full_env = dict(pinned)
            full_env.update(env)
            found[tv] = (full_env, ex)
        if all(found[t] is not None for t in found):
            break
    return found, None, ex

def solve_condition_vars(ex, varlist, cnames, env, domain):
    # fill condition-only vars with simple candidate sets; DFS with condition pruning using full eval
    if not cnames:
        return env if all(e.ev(env) != 0 for e in ex.conds) else None
    # order condition vars by number of conditions they appear in descending
    def cand_for(n):
        bits = varlist[n]
        if n[0] == 'flag': return [0,1]
        if n[0] in ('ram', 'dynram'):
            base = list(range(256))
            return base
        if n[0] == 'd':
            # bit likely
            cand = list(range(64))
            return cand
        return list(range(min(1 << min(bits, 12), 256)))
    ordered = sorted(cnames, key=lambda n: -sum(1 for e in ex.conds if n in {k for k,b in e.vars}))
    # quick backtracking; for ram bytes up to 256^k could blow; use conditions to prune by trying sequential
    remaining_conds = [e for e in ex.conds if not (e.vars <= set(env))]
    def bt(i, env, conds):
        if i == len(ordered):
            return env if all(e.ev(env) != 0 for e in conds) else None
        n = ordered[i]
        for val in cand_for(n):
            env[n] = val
            # check conditions whose vars are all assigned
            assigned = set(env)
            bad = False
            left = []
            for e in conds:
                e_names = {k for k,b in e.vars}
                if e_names <= assigned:
                    try:
                        if e.ev(env) == 0:
                            bad = True; break
                    except SolverUnsupported:
                        bad = True; break
                else:
                    left.append(e)
            if not bad:
                res = bt(i+1, env, left)
                if res is not None: return res
            del env[n]
        return None
    return bt(0, env, remaining_conds)

def derive(info, rom):
    site = [s for s,t in info.computed_targets.items()][0]
    targets = list(info.computed_targets[site])
    paths = cfg_paths(info, site)
    results = {}
    reasons = []
    for path in paths:
        found, err, ex = solve_path(info, rom, path, site, targets)
        if found is None:
            reasons.append(err or 'unsupported')
            continue
        for t, val in found.items():
            if val is not None and t not in results:
                results[t] = (val[0], val[1])
    missing = [t for t in targets if t not in results]
    return results, missing, reasons



def jump_index_constraint_parts(ex, env):
    parts = []
    flags = {"x": 0, "n": 0, "z": 0, "v": 0, "c": 0}
    flag_used = False
    for name, value in sorted(env.items(), key=lambda item: str(item[0])):
        kind = name[0]
        if kind == "ram":
            parts.append([(DIR_RAM8, name[1], value & 0xFF)])
        elif kind == "dynram":
            addr_e, byte_index, _size = ex.dynamic_reads[name]
            full = dict(env)
            for other, _bits in addr_e.vars:
                full.setdefault(other, 0)
            addr = addr_e.ev(full) & 0xFFFFFF
            if addr < 0xE00000:
                raise SolverUnsupported("dynamic RAM read resolved outside RAM")
            offset = (addr + byte_index) & 0xFFFF
            parts.append([(DIR_RAM8, offset, value & 0xFF)])
        elif kind == "d":
            parts.append([(DIR_D32, name[1], value & 0xFFFFFFFF)])
        elif kind == "flag":
            flags[name[1].lower()] = value & 1
            flag_used = True
        elif kind == "abase":
            parts.append([(DIR_A32, name[1], value & 0xFFFFFFFF)])
        else:
            raise SolverUnsupported("unknown index constraint variable %r"
                                    % (name,))
    for reg in sorted(ex.used_a):
        parts.append([(DIR_A_RAM, reg, 0x1000 + reg * 0x1000)])
    for offset, byte in sorted(ex.fixed_ram.items()):
        parts.append([(DIR_RAM8, offset, byte & 0xFF)])
    merged = _merge_constraint_lists(parts)
    if merged is None:
        raise SolverUnsupported("conflicting directed constraints")
    if flag_used:
        merged.append((DIR_CCR, 0,
                       (flags["x"] << 4) | (flags["n"] << 3)
                       | (flags["z"] << 2) | (flags["v"] << 1) | flags["c"]))
    return merged


_JUMP_DIRECTED_CACHE = {}


def derive_jump_index_states(info, rom):
    sites = [site for site, targets in info.computed_targets.items() if targets]
    if not sites:
        return {}, None
    key = (info.entry,
           tuple((site, tuple(sorted(info.computed_targets[site])))
                 for site in sorted(sites)))
    cached = _JUMP_DIRECTED_CACHE.get(key)
    if cached is not None:
        return cached
    if len(sites) != 1:
        result = (None, "jump targets not reachable by the generator at %06X: "
                  "multiple computed-jump sites" % sites[0])
        _JUMP_DIRECTED_CACHE[key] = result
        return result
    site = sites[0]
    targets = list(info.computed_targets[site])
    results, missing, reasons = derive(info, rom)
    if missing:
        details = []
        seen = set()
        for reason in reasons:
            if reason and reason not in seen:
                seen.add(reason)
                details.append(reason)
        if not details:
            details.append("no derived jump-index state takes target "
                           + ",".join("%06X" % target for target in missing))
        elif len(missing) < len(targets):
            details.append("no derived jump-index state takes target "
                           + ",".join("%06X" % target for target in missing))
        why = "; ".join(details)
        if len(why) > 200:
            why = why[:197] + "..."
        result = (None, "jump targets not reachable by the generator at %06X: %s"
                  % (site, why))
        _JUMP_DIRECTED_CACHE[key] = result
        return result
    directed = {}
    for target in targets:
        env, ex = results[target]
        try:
            constraints = jump_index_constraint_parts(ex, env)
        except SolverUnsupported as error:
            result = (None, "jump targets not reachable by the generator at "
                      "%06X: %s" % (site, error))
            _JUMP_DIRECTED_CACHE[key] = result
            return result
        directed[(site, target)] = constraints
    result = (directed, None)
    _JUMP_DIRECTED_CACHE[key] = result
    return result

class FunctionInfo:
    __slots__ = (
        "entry", "record", "addresses", "costs", "insns", "edges", "loops",
        "reasons", "ok", "memory_uses", "branch_edges", "branches", "exits",
        "exit_map", "exit_targets", "computed_sites", "computed_targets",
        "jump_directed", "rom",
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
        self.jump_directed = {}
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
        table_entries = function_table_entries()
        recovered_targets = recovered_jump_targets()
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
        if not self.reasons and any(self.computed_targets.values()):
            directed, problem = derive_jump_index_states(self, rom)
            if problem is not None:
                self.reasons.append(problem)
            else:
                self.jump_directed = directed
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
        "origin", "mode", "writer_lines",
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
    candidate.mode = "exact"
    if meta is not None:
        values = parse_meta(meta)
        candidate.mode = values.get("mode", "exact")
        if candidate.mode not in ("exact", "live"):
            raise VerifyError("%s: mode=%r is neither exact nor live"
                              % (meta, candidate.mode))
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
    denied -= ALLOWED_JUMP_OUT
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
    if name in ALLOWED_JUMP_OUT and not expanded:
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
    if name in ALLOWED_JUMP_OUT and not expanded:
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


def computed_membership_problem(text, target, origin, exit_context):
    recovered = getattr(exit_context, "computed_targets", {}).get(origin, ())
    if recovered and target not in recovered:
        return ("%s target 0x%06X is not in the recovered target set of 0x%06X"
                % (text, target, origin))
    return None


def lint_tokens(tokens, fn, headers, expanded, fragment=False,
                registers=None, exit_context=None):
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
            if text in ALLOWED_DIVIDE_TRAP and not expanded and is_call:
                arguments, _end = call_arguments(tokens, position + 1)
                site = literal_value(arguments[1]) \
                    if len(arguments) == 2 else None
                if len(arguments) != 2 or len(arguments[0]) != 1 \
                        or arguments[0][0].text != "c" or site is None:
                    error(token, "%s needs (c, the literal address of a "
                          "divu or divs of %06X)" % (text, fn))
                    continue
                divide = getattr(exit_context, "insns", {}).get(
                    site & 0xFFFFFF)
                if divide is None or divide.op not in ("divu", "divs"):
                    error(token, "%s site 0x%06X is not a divu or divs of "
                          "%06X" % (text, site & 0xFFFFFF, fn))
                continue
            if text in ALLOWED_JUMP_OUT:
                if expanded or fragment or not is_call:
                    error(token, "%s must be called in the hand body"
                          % text)
                    continue
                arguments, _end = call_arguments(tokens, position + 1)
                if len(arguments) != 3 or any(not part for part in arguments):
                    error(token, "%s needs (c, target, exit site)" % text)
                    continue
                if len(arguments[0]) != 1 or arguments[0][0].text != "c":
                    error(token, "%s takes c as its first argument" % text)
                    continue
                target = literal_value(arguments[1])
                origin = literal_value(arguments[2])
                if origin is None:
                    error(token, "%s exit site must be an integer literal"
                          % text)
                    continue
                origin &= 0xFFFFFF
                exits = exit_context.exits if exit_context is not None else ()
                direct_exits = [exit_item for exit_item in exits
                                if exit_item["site"] == origin
                                and exit_item["kind"] in ("jump", "fall")]
                computed_site = any(exit_item["site"] == origin
                                    and exit_item["kind"] == "computed"
                                    for exit_item in exits)
                if direct_exits:
                    if target is None:
                        error(token, "%s target at 0x%06X must be an integer "
                              "literal because the original jumps directly"
                              % (text, origin))
                        continue
                    target &= 0xFFFFFF
                    if exit_context is None \
                            or target not in exit_context.exit_targets:
                        error(token, "%s target 0x%06X is not an exit target "
                              "of %06X" % (text, target, fn))
                        continue
                    if not any(exit_item["target"] == target
                               and exit_item["site"] == origin
                               for exit_item in direct_exits):
                        error(token, "%s origin 0x%06X is not the exit site "
                              "for target 0x%06X of %06X"
                              % (text, origin, target, fn))
                elif computed_site:
                    if target is not None:
                        target &= 0xFFFFFF
                        problem = computed_membership_problem(
                            text, target, origin, exit_context)
                        if problem is not None:
                            error(token, problem)
                else:
                    error(token, "%s origin 0x%06X is not an exit site of "
                          "%06X" % (text, origin, fn))
                continue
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


def lint_raw(source, fn, declared_sync, headers, exit_context=None):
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
    errors.extend(lint_tokens(code, fn, headers, expanded=False,
                              exit_context=exit_context))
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


FOLD_PRECEDENCE = {
    "||": 1, "&&": 2, "|": 3, "^": 4, "&": 5,
    "==": 6, "!=": 6, "<": 7, "<=": 7, ">": 7, ">=": 7,
    "<<": 8, ">>": 8, "+": 9, "-": 9, "*": 10, "/": 10, "%": 10,
}
FOLD_TOKENS = frozenset(
    ["(", ")", "+", "-", "*", "/", "%", "<<", ">>", "<", "<=", ">", ">=",
     "==", "!=", "&", "|", "^", "~", "!", "&&", "||", "?", ":"]
)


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


def _fold_tokens(tokens):
    count = len(tokens)

    def primary(pos):
        if pos >= count:
            return None, pos
        token = tokens[pos]
        if token.kind == "num":
            value = integer_literal_value(token.text)
            return (None, pos) if value is None else (value, pos + 1)
        if token.text == "(":
            value, end = ternary(pos + 1)
            if value is not None and end < count and \
                    tokens[end].text == ")":
                return value, end + 1
            return None, pos
        if token.text in ("+", "-", "~", "!"):
            value, end = unary(pos + 1)
            if value is None:
                return None, pos
            if token.text == "+":
                return value, end
            if token.text == "-":
                return (-value) & 0xFFFFFFFF, end
            if token.text == "~":
                return (~value) & 0xFFFFFFFF, end
            return int(not value), end
        return None, pos

    def unary(pos):
        return primary(pos)

    def binary(pos, minimum):
        left, pos = unary(pos)
        if left is None:
            return None, pos
        while pos < count:
            op = tokens[pos].text
            precedence = FOLD_PRECEDENCE.get(op)
            if precedence is None or precedence < minimum:
                break
            right, end = binary(pos + 1, precedence + 1)
            if right is None:
                break
            combined = _fold_apply(op, left, right)
            if combined is None:
                break
            left, pos = combined, end
        return left, pos

    def ternary(pos):
        condition, pos = binary(pos, 0)
        if condition is None:
            return None, pos
        if pos < count and tokens[pos].text == "?":
            first, after_first = ternary(pos + 1)
            if first is None or after_first >= count or \
                    tokens[after_first].text != ":":
                return condition, pos
            second, end = ternary(after_first + 1)
            if second is None:
                return condition, pos
            return (first if condition else second), end
        return condition, pos

    found = []
    for start in range(count):
        token = tokens[start]
        if not (token.kind == "num" or token.text in
                ("(", "+", "-", "~", "!")):
            continue
        value, end = ternary(start)
        if value is None or end <= start:
            continue
        span = tokens[start:end]
        has_operator = any(not (item.kind == "num"
                                or item.text in ("(", ")"))
                           for item in span)
        if not has_operator:
            continue
        if any(other_start <= start and end <= other_end
               and (other_start < start or end < other_end)
               for other_start, other_end, _value in found):
            continue
        found = [item for item in found
                 if not (start <= item[0] and item[1] <= end
                         and (start < item[0] or item[1] < end))]
        found.append((start, end, value))
    return found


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
    """A parsed C expression: VALUE is its value when C folds it to a
    constant (None otherwise), START and END its token span."""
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
    """C expressions with C's precedence and associativity, tolerant of
    whatever else a function body holds: what it cannot parse ends the
    expression there."""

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
        """The type words of a cast `( words )` at POS, or None."""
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
        """Every outermost expression of the token list."""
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
    """The operands of a run of one associative operator (or of + and -),
    left to right, each with its sign."""
    if node.kind == "binary" and (
            node.op == family or (family == "+" and node.op in ("+", "-"))):
        left = _chain_operands(node.children[0], family)
        right = _chain_operands(node.children[1], family)
        if node.op == "-":
            right = [(-sign, operand) for sign, operand in right]
        return left + right
    return [(1, node)]


def fold_records(node, found):
    """(start, end, value, wide) of every constant C folds: each largest
    constant subexpression, and each run of constant operands of + - * & | ^
    that follows another operand, which C computes once whatever the order
    (x + A + B is x + (A + B) for unsigned values). An operator binds what
    its precedence gives it and nothing more. WIDE is the value under a
    fold's outer casts, None when it has none."""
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
    tokens = strip_jump_to_expansions(tokens)
    errors.extend(lint_tokens(tokens, fn, headers, expanded=True,
                              registers=registers))
    try:
        errors.extend("after preprocessing, " + problem
                      for problem in division_errors(tokens))
    except LintError as error:
        errors.append("after preprocessing: %s" % error)
    return errors


DIVISION_OPERATORS = frozenset({"/", "%", "/=", "%="})
INTEGER_TYPE_BITS = {
    "char": 8, "int8_t": 8, "uint8_t": 8, "_Bool": 1,
    "short": 16, "int16_t": 16, "uint16_t": 16,
    "int": 32, "unsigned": 32, "signed": 32, "int32_t": 32, "uint32_t": 32,
    "long": 64, "int64_t": 64, "uint64_t": 64, "size_t": 64,
    "intptr_t": 64, "uintptr_t": 64,
}
DIVIDE_EXITS = frozenset({"return", "m68k_divide_by_zero"})


def statement_end(tokens, start):
    """Index of the last token of the C statement that begins at start."""
    text = tokens[start].text
    if text == "{":
        return matching_token(tokens, start)
    if text == "if":
        end = statement_end(tokens, matching_token(tokens, start + 1) + 1)
        if end + 1 < len(tokens) and tokens[end + 1].text == "else":
            end = statement_end(tokens, end + 2)
        return end
    if text in ("for", "while", "switch"):
        return statement_end(tokens, matching_token(tokens, start + 1) + 1)
    if text == "do":
        body_end = statement_end(tokens, start + 1)
        close = matching_token(tokens, body_end + 2)
        return close + 1
    depth = 0
    for position in range(start, len(tokens)):
        item = tokens[position].text
        if item in ("(", "[", "{"):
            depth += 1
        elif item in (")", "]", "}"):
            depth -= 1
        elif item == ";" and depth == 0:
            return position
    return len(tokens) - 1


def division_operand(tokens, start, compound=False):
    """The token range [start, end) of the divisor after / or % (the whole
    right side after /= or %=)."""
    if compound:
        depth = 0
        for position in range(start, len(tokens)):
            text = tokens[position].text
            if text in ("(", "[", "{"):
                depth += 1
            elif text in (")", "]", "}"):
                if depth == 0:
                    return start, position
                depth -= 1
            elif text in (";", ",") and depth == 0:
                return start, position
        return start, len(tokens)
    position = start
    while position < len(tokens):
        text = tokens[position].text
        if text in ("-", "+", "~", "!"):
            position += 1
            continue
        if text == "(":
            close = matching_token(tokens, position)
            inner = tokens[position + 1:close]
            if inner and all(item.kind == "id" and (
                    item.text in INTEGER_TYPE_BITS or item.text == "const")
                    for item in inner):
                position = close + 1
                continue
            return start, close + 1
        break
    if position >= len(tokens):
        return start, position
    position += 1
    while position < len(tokens):
        text = tokens[position].text
        if text in ("(", "["):
            position = matching_token(tokens, position) + 1
        elif text in ("->", "."):
            position += 2
        elif text in ("++", "--"):
            position += 1
        else:
            break
    return start, position


def constant_value(items):
    kept = []
    position = 0
    while position < len(items):
        if items[position].text == "(":
            close = matching_token(items, position)
            if close > position + 1 and all(
                    item.text in INTEGER_TYPE_BITS or item.text == "const"
                    for item in items[position + 1:close]):
                position = close + 1
                continue
        kept.append(items[position])
        position += 1
    if len(kept) == 1:
        return integer_literal_value(kept[0].text)
    for first, last, value in _fold_tokens(kept):
        if first == 0 and last == len(kept):
            return value
    return None


def strip_outer_parentheses(items):
    while len(items) >= 2 and items[0].text == "(" and \
            matching_token(items, 0) == len(items) - 1:
        items = items[1:-1]
    return items


def guarded_variable(items, declared_bits):
    """The variable a divisor or a guard tests, when it is a plain local
    under casts that keep every bit of it (so zero stays zero), else None."""
    items = strip_outer_parentheses(list(items))
    cast_bits = []
    while items and items[0].text == "(":
        close = matching_token(items, 0)
        inner = [item.text for item in items[1:close] if item.text != "const"]
        bits = [INTEGER_TYPE_BITS.get(word) for word in inner]
        if not inner or None in bits:
            return None
        cast_bits.append(max(bits))
        items = strip_outer_parentheses(items[close + 1:])
    if len(items) != 1 or items[0].kind != "id":
        return None
    name = items[0].text
    width = declared_bits.get(name)
    if width is None or any(bits < width for bits in cast_bits):
        return None
    return name


def zero_test(condition, declared_bits):
    """(variable, True) for `v == 0`/`!v`, (variable, False) for `v != 0`/`v`."""
    condition = strip_outer_parentheses(list(condition))
    texts = [item.text for item in condition]
    for operator, equal in (("==", True), ("!=", False)):
        if texts.count(operator) == 1 and "&&" not in texts \
                and "||" not in texts and "?" not in texts:
            split = texts.index(operator)
            left, right = condition[:split], condition[split + 1:]
            if literal_value(right) == 0:
                name = guarded_variable(left, declared_bits)
            elif literal_value(left) == 0:
                name = guarded_variable(right, declared_bits)
            else:
                return None
            return (name, equal) if name else None
    if texts and texts[0] == "!":
        name = guarded_variable(condition[1:], declared_bits)
        return (name, True) if name else None
    name = guarded_variable(condition, declared_bits)
    return (name, False) if name else None


def single_assignment_locals(tokens, body_start, body_end, parameters):
    """Locals and parameters of one function written only where declared,
    with the bit width of their declared integer type."""
    declared = dict(parameters)
    writes = {}
    for position in range(body_start, body_end):
        token = tokens[position]
        if token.kind != "id":
            continue
        previous = tokens[position - 1].text
        following = tokens[position + 1].text if position + 1 < body_end \
            else ""
        if previous in INTEGER_TYPE_BITS and following in ("=", ";", ","):
            bits = INTEGER_TYPE_BITS[previous]
            declared[token.text] = None if token.text in declared else bits
            continue
        if previous in ("&", "++", "--") or following in (
                "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
                "<<=", ">>=") or (following == "=" and previous != "->"):
            if previous == "&" and position >= 2 and operand_end(
                    tokens[position - 2]):
                continue
            writes[token.text] = writes.get(token.text, 0) + 1
    return {name: bits for name, bits in declared.items()
            if bits is not None and not writes.get(name)}


def function_spans(tokens):
    """(body '{', body '}', {parameter: bits}) of every function defined."""
    spans = []
    depth = 0
    for position, token in enumerate(tokens):
        if token.text == "{":
            if depth == 0 and position > 0 and tokens[position - 1].text == ")":
                close = matching_token(tokens, position)
                open_paren = position - 1
                level = 0
                while open_paren >= 0:
                    text = tokens[open_paren].text
                    if text == ")":
                        level += 1
                    elif text == "(":
                        level -= 1
                        if level == 0:
                            break
                    open_paren -= 1
                parameters = {}
                for index in range(open_paren + 1, position - 1):
                    item = tokens[index]
                    if item.kind == "id" and index > 0 and \
                            tokens[index - 1].text in INTEGER_TYPE_BITS and \
                            tokens[index + 1].text in (",", ")"):
                        parameters[item.text] = INTEGER_TYPE_BITS[
                            tokens[index - 1].text]
                spans.append((position, close, parameters))
            depth += 1
        elif token.text == "}":
            depth -= 1
    return spans


def last_statement(tokens, start, end):
    if tokens[start].text != "{":
        return start
    last = start
    position = start + 1
    while position < end:
        last = position
        position = statement_end(tokens, position) + 1
    return last


def innermost_block(tokens, inside, body_start, body_end):
    best = None
    for position in range(body_start, inside):
        if tokens[position].text != "{":
            continue
        close = matching_token(tokens, position)
        if close > inside and (best is None or position > best[0]):
            best = (position, close)
    return best


def division_guarded(tokens, position, name, body_start, body_end,
                     declared_bits):
    for start in range(body_start + 1, position):
        if tokens[start].text != "if":
            continue
        close = matching_token(tokens, start + 1)
        test = zero_test(tokens[start + 2:close], declared_bits)
        if test is None or test[0] != name:
            continue
        then_start = close + 1
        then_end = statement_end(tokens, then_start)
        else_start = else_end = None
        if then_end + 1 < len(tokens) and tokens[then_end + 1].text == "else":
            else_start = then_end + 2
            else_end = statement_end(tokens, else_start)
        is_zero = test[1]
        if not is_zero and then_start <= position <= then_end:
            return True
        if is_zero and else_start is not None and \
                else_start <= position <= else_end:
            return True
        whole_end = else_end if else_end is not None else then_end
        if not is_zero or position <= whole_end:
            continue
        if tokens[last_statement(tokens, then_start, then_end)].text \
                not in DIVIDE_EXITS:
            continue
        block = innermost_block(tokens, start, body_start, body_end)
        if block is not None and block[0] < position < block[1]:
            return True
    return False


def division_errors(tokens):
    """A C division by zero is undefined behaviour where the 68000 traps:
    a divisor must be a nonzero constant or a local tested against zero."""
    errors = []
    for body_start, body_end, parameters in function_spans(tokens):
        declared_bits = single_assignment_locals(tokens, body_start, body_end,
                                                 parameters)
        for position in range(body_start, body_end):
            token = tokens[position]
            if token.text not in DIVISION_OPERATORS:
                continue
            start, end = division_operand(tokens, position + 1,
                                          token.text in ("/=", "%="))
            operand = tokens[start:end]
            if operand and all(item.kind == "num" or item.text in FOLD_TOKENS
                               or item.text in INTEGER_TYPE_BITS
                               for item in operand):
                if constant_value(operand) == 0:
                    errors.append("line %d: %s by the constant zero"
                                  % (token.line, token.text))
                continue
            name = guarded_variable(operand, declared_bits)
            if name is not None and division_guarded(
                    tokens, position, name, body_start, body_end,
                    declared_bits):
                continue
            errors.append(
                "line %d: %s by %s, which is not a nonzero constant or a "
                "local tested against zero first (a C division by zero is "
                "undefined behaviour where the 68000 traps: test the divisor "
                "and call m68k_divide_by_zero(c, <divide site>))"
                % (token.line, token.text,
                   " ".join(item.text for item in operand) or "nothing"))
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
    shared = verify_loops.shared_heads(info)
    for head, back in info.loops:
        if head in shared:
            proofs[head] = (None, "the back edges at %s share the head; a "
                            "count of one says nothing about the other, so "
                            "no count is claimed"
                            % ",".join("%06X" % item for item in shared[head]))
            continue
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


# Static facts from the straight-line chain before an instruction: the
# chain walks back through instructions that have exactly one predecessor
# and starts from "anything"; every transfer below over-approximates the
# values a data register's low word can hold and the flags N Z V C can
# take, so a branch outcome or a nonzero divisor it finds holds in every
# run of the original.
CHAIN_LIMIT = 48
ALL_FLAGS = frozenset((n, z, v, c) for n in (0, 1) for z in (0, 1)
                      for v in (0, 1) for c in (0, 1))
CONDITION_TESTS = (
    lambda n, z, v, c: True, lambda n, z, v, c: False,
    lambda n, z, v, c: not c and not z, lambda n, z, v, c: bool(c or z),
    lambda n, z, v, c: not c, lambda n, z, v, c: bool(c),
    lambda n, z, v, c: not z, lambda n, z, v, c: bool(z),
    lambda n, z, v, c: not v, lambda n, z, v, c: bool(v),
    lambda n, z, v, c: not n, lambda n, z, v, c: bool(n),
    lambda n, z, v, c: n == v, lambda n, z, v, c: n != v,
    lambda n, z, v, c: not z and n == v, lambda n, z, v, c: bool(z or n != v),
)
FLAGS_KEPT_OPS = frozenset({
    "movea", "lea", "pea", "bra", "bcc", "dbcc", "jmp", "exg", "movem",
    "adda", "suba", "nop",
})
WORD_VALUES = range(0x10000)
BYTE_VALUES = range(0x100)


def condition_holds(cond, flags):
    return bool(CONDITION_TESTS[cond](*flags))


def logic_flags(value, bits):
    return ((value >> (bits - 1)) & 1, int(value & ((1 << bits) - 1) == 0),
            0, 0)


def arithmetic_flags(source, destination, result, bits, subtract):
    mask = (1 << bits) - 1
    source &= mask
    destination &= mask
    result &= mask
    if subtract:
        carry = int(destination < source)
        overflow = (((source ^ destination) & (result ^ destination))
                    >> (bits - 1)) & 1
    else:
        carry = int(source + destination > mask)
        overflow = (((source ^ result) & (destination ^ result))
                    >> (bits - 1)) & 1
    return ((result >> (bits - 1)) & 1, int(result == 0), overflow, carry)


class ChainState:
    def __init__(self):
        self.words = [None] * 8
        self.flags = ALL_FLAGS
        self.flag_source = None

    def word_set(self, register):
        known = self.words[register]
        return WORD_VALUES if known is None else known

    def write(self, register, values):
        self.words[register] = None if values is None else frozenset(values)
        if self.flag_source is not None and self.flag_source[0] == register:
            self.flag_source = None

    def set_flags(self, register, operand_values, flag_of):
        """Flags as a function of one operand value; when that operand is a
        data register still unchanged at the branch, the branch outcome also
        narrows the register."""
        self.flags = frozenset(flag_of(value) for value in operand_values)
        self.flag_source = None if register is None else (register, flag_of)

    def branch(self, cond, taken):
        self.flags = frozenset(flags for flags in self.flags
                               if condition_holds(cond, flags) == taken)
        if self.flag_source is not None:
            register, flag_of = self.flag_source
            self.words[register] = frozenset(
                value for value in self.word_set(register)
                if condition_holds(cond, flag_of(value)) == taken)


def size_bits(size):
    return {1: 8, 2: 16, 4: 32}.get(size, 16)


def merged_low(old, new, bits):
    if bits >= 16:
        return new & 0xFFFF
    return (old & 0xFF00) | (new & 0xFF)


def rom_operand_values(state, operand, size, rom):
    """Values a ROM operand can read, or None when not a constant ROM read."""
    if size not in (1, 2):
        return None
    if operand.mode in ("absw", "absl", "pcdisp"):
        addresses = [operand.value & 0xFFFFFF]
    elif operand.mode == "pcindex" and not operand.xareg \
            and not operand.xlong and state.words[operand.xreg] is not None:
        addresses = [(operand.value + sign_extend(index, 16)) & 0xFFFFFF
                     for index in state.words[operand.xreg]]
    else:
        return None
    values = set()
    for address in addresses:
        if address + size > len(rom) or (size == 2 and address & 1):
            return None
        values.add(rom[address] if size == 1
                   else (rom[address] << 8) | rom[address + 1])
    return values


def chain_transfer(state, insn, rom):
    op = insn.op
    bits = size_bits(insn.size)
    mask = (1 << min(bits, 16)) - 1
    destination = insn.dst
    register = destination.reg if destination is not None \
        and destination.mode == "dreg" else None
    source = insn.src
    if op in ("tst", "cmpi", "cmp") and bits <= 16:
        operand = destination if op != "tst" else (destination or source)
        if op == "cmp" and source is not None and source.mode != "imm":
            operand = None
        if operand is not None:
            if operand.mode == "dreg":
                values = {value & mask for value in
                          state.word_set(operand.reg)}
                tracked = operand.reg
            else:
                values = WORD_VALUES if bits == 16 else BYTE_VALUES
                tracked = None
            if op == "tst":
                state.set_flags(tracked, values,
                                lambda value: logic_flags(value, bits))
            else:
                immediate = source.value & mask
                state.set_flags(tracked, values, lambda value:
                                arithmetic_flags(immediate, value,
                                                 value - immediate, bits,
                                                 True))
            return
    if op in ("tst", "cmpi", "cmp", "cmpa", "btst"):
        state.flags = ALL_FLAGS
        state.flag_source = None
        return
    if op in ("divu", "divs") and source is not None \
            and source.mode == "dreg":
        survivors = {value for value in state.word_set(source.reg) if value}
        for index in range(8):
            if writes_data_register(insn, index):
                state.write(index, None)
        if not writes_data_register(insn, source.reg):
            state.write(source.reg, survivors)
        state.flags = ALL_FLAGS
        state.flag_source = None
        return
    if op == "moveq" and register is not None:
        value = sign_extend(source.value & 0xFF, 8) & 0xFFFFFFFF
        state.write(register, {value & 0xFFFF})
        state.flags = frozenset({logic_flags(value, 32)})
        state.flag_source = None
        return
    if op in ("move", "clr") and register is not None and \
            insn.size in (1, 2, 4):
        if op == "clr":
            news = {0}
        elif source.mode == "imm":
            news = {source.value & ((1 << bits) - 1)}
        elif source.mode == "dreg" and bits <= 16:
            news = {value & mask for value in state.word_set(source.reg)}
        else:
            news = rom_operand_values(state, source, insn.size, rom)
        if news is None:
            state.write(register, None if bits >= 16 else
                        {(old & 0xFF00) | byte
                         for old in state.word_set(register)
                         for byte in BYTE_VALUES}
                        if state.words[register] is not None
                        and len(state.words[register]) <= 64 else None)
            state.flags = ALL_FLAGS
            state.flag_source = None
            return
        olds = state.word_set(register) if bits < 16 else (0,)
        if bits < 16 and len(olds) * len(news) > 0x40000:
            state.write(register, None)
        else:
            state.write(register, {merged_low(old, new, bits)
                                   for old in olds for new in news})
        if bits <= 16:
            state.set_flags(register, state.word_set(register),
                            lambda value: logic_flags(value & mask, bits))
        elif len(news) == 1 and source.mode == "imm":
            state.flags = frozenset({logic_flags(next(iter(news)), 32)})
            state.flag_source = None
        else:
            state.flags = ALL_FLAGS
            state.flag_source = None
        return
    if op in ("addq", "subq", "addi", "subi", "andi") and \
            register is not None and source.mode == "imm":
        immediate = source.value & 0xFFFFFFFF
        subtract = op in ("subq", "subi")
        olds = state.word_set(register)
        if op == "andi":
            keep = 0xFF00 if bits == 8 else 0
            results = {(old & keep) | (old & immediate & mask)
                       for old in olds}
        elif subtract:
            results = {merged_low(old, (old & mask) - immediate, bits)
                       for old in olds}
        else:
            results = {merged_low(old, (old & mask) + immediate, bits)
                       for old in olds}
        state.write(register, results)
        if bits <= 16:
            if op == "andi":
                state.set_flags(register, results, lambda value:
                                logic_flags(value & mask, bits))
            else:
                state.flags = frozenset(
                    arithmetic_flags(immediate, old,
                                     old - immediate if subtract
                                     else old + immediate, bits, subtract)
                    for old in {value & mask for value in olds})
                state.flag_source = None
        else:
            state.flags = ALL_FLAGS
            state.flag_source = None
        return
    for index in range(8):
        if writes_data_register(insn, index) or (
                op in ("swap", "ext") and destination is not None
                and destination.mode == "dreg" and destination.reg == index):
            state.write(index, None)
    if op not in FLAGS_KEPT_OPS and not (
            op in ("addq", "subq") and destination is not None
            and destination.mode == "areg"):
        state.flags = ALL_FLAGS
        state.flag_source = None


def chain_before(info, addr):
    """[(instruction, taken or None)] executed on every path that reaches
    addr through single-predecessor instructions, oldest first."""
    preds = predecessors(info)
    chain = []
    current = addr
    seen = {addr}
    while len(chain) < CHAIN_LIMIT and current != info.entry:
        sources = preds.get(current, [])
        if len(sources) != 1:
            break
        source = sources[0]
        if source in seen:
            break
        seen.add(source)
        insn = info.insns[source]
        taken = None
        if insn.op in ("bcc", "dbcc"):
            fall = source + insn.length
            branch = insn.target & 0xFFFFFF
            if branch == fall:
                taken = None
            elif current == branch:
                taken = True
            else:
                taken = False
        chain.append((source, taken))
        current = source
    chain.reverse()
    return chain


def chain_state(info, rom, addr):
    state = ChainState()
    for source, taken in chain_before(info, addr):
        insn = info.insns[source]
        chain_transfer(state, insn, rom)
        if insn.op == "bcc" and taken is not None:
            state.branch(insn.cond, taken)
    return state


def infeasible_branch_edges(info, rom):
    """{(from, to): reason} for the edges of conditional branches whose
    condition the chain before them decides."""
    found = {}
    for addr in info.addresses:
        insn = info.insns[addr]
        if insn.op != "bcc":
            continue
        fall = addr + insn.length
        branch = insn.target & 0xFFFFFF
        if branch == fall:
            continue
        state = chain_state(info, rom, addr)
        outcomes = {condition_holds(insn.cond, flags)
                    for flags in state.flags}
        if len(outcomes) != 1:
            continue
        always = outcomes.pop()
        dead = fall if always else branch
        if (addr, dead) not in info.edges:
            continue
        found[(addr, dead)] = (
            "b%s at %06X is always %s: the flags that reach it are %s"
            % (CC_NAMES[insn.cond], addr, "taken" if always else "not taken",
               ",".join("NZVC=%d%d%d%d" % flags
                        for flags in sorted(state.flags)) or "none"))
    return found


def unreachable_parts(info, infeasible):
    """Instructions and edges no run can reach once the infeasible edges
    are removed."""
    successors = {}
    for source, target in info.edges:
        if (source, target) not in infeasible:
            successors.setdefault(source, []).append(target)
    live = set()
    stack = [info.entry]
    while stack:
        node = stack.pop()
        if node in live:
            continue
        live.add(node)
        stack.extend(successors.get(node, ()))
    dead_insns = {addr for addr in info.addresses if addr not in live}
    dead_edges = {edge for edge in info.edges
                  if edge in infeasible or edge[0] in dead_insns}
    return dead_insns, dead_edges


def divide_sites(info, rom):
    """[(site, source register or -1, proof or None)] of every divu/divs
    whose divisor is not an immediate; proof says why it is never zero."""
    sites = []
    for addr in info.addresses:
        insn = info.insns[addr]
        if insn.op not in ("divu", "divs") or insn.src is None:
            continue
        if insn.src.mode == "imm":
            if insn.src.value & 0xFFFF == 0:
                sites.append((addr, -1, None))
            continue
        if insn.src.mode != "dreg":
            sites.append((addr, -1, None))
            continue
        state = chain_state(info, rom, addr)
        values = state.words[insn.src.reg]
        proof = None
        if values is not None and 0 not in values:
            proof = ("d%d.w before %06X is one of %d values, none zero"
                     % (insn.src.reg, addr, len(values)))
        sites.append((addr, insn.src.reg, proof))
    return sites


# A dbf counter the caller passes runs up to 65536 iterations on a random
# word; generated states keep its low word at or below this, so that a run
# ends in reasonable time. Writer states.txt lines are not capped.
COUNTER_CAP = 0xFF


def caller_counters(info):
    """{register: [dbf addresses]} for dbf counters whose value at the loop
    is the caller's: walking back from the loop's entry edges reaches the
    function entry through no write of the register but dbf, addq and subq
    steps."""
    preds = predecessors(info)
    counters = {}
    for head, back in info.loops:
        insn = info.insns[back]
        if insn.op != "dbcc":
            continue
        register = insn.dst.reg
        body = natural_loop(info, head, back)
        stack = [source for source in preds[head] if source not in body]
        if head == info.entry:
            stack.append(head)
        seen = set()
        from_caller = bool(stack)
        reaches_entry = False
        while stack and from_caller:
            node = stack.pop()
            if node in seen:
                continue
            seen.add(node)
            step = info.insns[node]
            if writes_data_register(step, register) and not (
                    step.op in ("dbcc", "addq", "subq")
                    and step.dst is not None and step.dst.mode == "dreg"):
                from_caller = False
                break
            if node == info.entry:
                reaches_entry = True
            stack.extend(preds[node])
        if from_caller and reaches_entry:
            counters.setdefault(register, []).append(back)
    return counters


CALLER_VALUE_LIMIT = 16
_ENTRY_POINTS_CACHE = {}
_ANALYSED_INSNS = {}


def analysed_instructions():
    """Every instruction address some function of functions.json holds."""
    key = os.path.abspath(FUNCTIONS_JSON)
    cached = _ANALYSED_INSNS.get(key)
    if cached is None:
        cached = {insn["address"] for item in iter_functions(FUNCTIONS_JSON)
                  for insn in item["instructions"] or ()}
        _ANALYSED_INSNS[key] = cached
    return cached


_UNANALYSED_REFS = {}
PC_RELATIVE_OPCODES = (0x4EBA, 0x4EFA, 0x487A) + tuple(
    0x41FA | an << 9 for an in range(8))


def unanalysed_references(fn, rom):
    """[(offset, form)] of every reference to FN that lies in no analysed
    instruction: code or data the call graph cannot see, whose register
    values the walk back therefore cannot read. Searched: FN as a 32-bit
    word anywhere (abs.l jsr, jmp, pea, lea, move and pointer tables), abs.w
    jsr, jmp, pea and lea when FN is below 0x8000, and every 8- and 16-bit
    pc-relative bra, bsr, bcc and dbcc and d16(pc) jsr, jmp, pea and lea
    whose target is FN. A hit in data is a false alarm that only refuses the
    caller values, never accepts more."""
    key = (os.path.abspath(FUNCTIONS_JSON), fn, hashlib.sha256(rom).digest())
    cached = _UNANALYSED_REFS.get(key)
    if cached is not None:
        return cached
    known = analysed_instructions()

    def analysed(offset):
        return offset in known or any(
            offset - back in known
            and decode(rom, offset - back).length > back
            for back in (2, 4, 6, 8))

    found = set()
    long_word = fn.to_bytes(4, "big")
    offset = rom.find(long_word)
    while offset >= 0:
        if offset % 2 == 0 and not analysed(offset):
            found.add((offset, "a 32-bit word"))
        offset = rom.find(long_word, offset + 1)
    if fn < 0x8000:
        for opcode in (0x4EB8, 0x4EF8, 0x4878) + tuple(
                0x41F8 | an << 9 for an in range(8)):
            pattern = opcode.to_bytes(2, "big") + fn.to_bytes(2, "big")
            offset = rom.find(pattern)
            while offset >= 0:
                if offset % 2 == 0 and not analysed(offset):
                    found.add((offset, "an abs.w reference"))
                offset = rom.find(pattern, offset + 1)
    low = max(0, fn - 0x8000) & ~1
    high = min(len(rom) - 4, fn + 0x8000)
    for offset in range(low, high, 2):
        word = (rom[offset] << 8) | rom[offset + 1]
        target = None
        if word & 0xF000 == 0x6000:
            disp = word & 0xFF
            if disp == 0:
                disp = (rom[offset + 2] << 8) | rom[offset + 3]
                target = offset + 2 + sign_extend(disp, 16)
            elif disp != 0xFF:
                target = offset + 2 + sign_extend(disp, 8)
        elif word & 0xF0F8 == 0x50C8 or word in PC_RELATIVE_OPCODES:
            disp = (rom[offset + 2] << 8) | rom[offset + 3]
            target = offset + 2 + sign_extend(disp, 16)
        if target == fn and not analysed(offset):
            found.add((offset, "a pc-relative reference"))
    result = sorted(found)
    _UNANALYSED_REFS[key] = result
    return result


def entry_points(fn):
    """(function, address) pairs after whose instructions control is at FN's
    entry: every call, tail, table and indirect site the call graph records
    in another function (FN's own back edge to its entry is not a caller),
    and FN's entry itself inside another function's body (a fall or branch
    into it)."""
    key = (os.path.abspath(FUNCTIONS_JSON), fn)
    cached = _ENTRY_POINTS_CACHE.get(key)
    if cached is not None:
        return cached
    path = os.path.join(ROOT, "build", "analysis", "callgraph.json")
    try:
        with open(path, "r", encoding="utf-8") as handle:
            graph = json.load(handle)
    except (OSError, ValueError) as error:
        raise VerifyError("cannot read %s: %s" % (path, error))
    points = set()
    for edge in graph.get("edges", []):
        if edge.get("to") == fn and edge.get("from") != fn:
            for site in edge.get("sites", []):
                points.add((edge["from"], site))
    for item in iter_functions(FUNCTIONS_JSON):
        if item["address"] == fn:
            continue
        if any(insn["address"] == fn for insn in item["instructions"] or ()):
            points.add((item["address"], fn))
    result = sorted(points)
    _ENTRY_POINTS_CACHE[key] = result
    return result


def immediate_load(insn, register):
    """The low word INSN loads into d<REGISTER> from an immediate, or None."""
    dst = insn.dst
    if dst is None or dst.mode != "dreg" or dst.reg != register:
        return None
    if insn.op == "moveq" and insn.src is not None:
        return sign_extend(insn.src.value, 8) & 0xFFFF
    if (insn.op == "move" and insn.size in (2, 4) and insn.src is not None
            and insn.src.mode == "imm"):
        return insn.src.value & 0xFFFF
    if insn.op == "clr" and insn.size in (2, 4):
        return 0
    return None


def walk_predecessors(caller):
    """The caller's predecessors plus the fall from each call to the
    instruction after it, which the CFG leaves out: a walk back must meet
    the call, not stop short of it."""
    preds = {addr: list(sources)
             for addr, sources in predecessors(caller).items()}
    for addr in caller.addresses:
        insn = caller.insns[addr]
        if insn.flow in ("call", "callind"):
            after = addr + insn.length
            if after in preds and addr not in preds[after]:
                preds[after].append(addr)
    return preds


def values_before(caller, point, register):
    """(low words d<REGISTER> can hold when CALLER reaches POINT, reasons it
    can hold others): every path back from POINT must reach an immediate
    load of the register; a path that meets a call, another write or a
    dead end gives a reason."""
    preds = walk_predecessors(caller)
    if point not in preds:
        return set(), ["%06X is not an instruction of %06X"
                       % (point, caller.entry)]
    values = set()
    unknown = []
    stack = list(preds[point])
    if not stack:
        unknown.append("nothing in %06X runs before %06X, so d%d is its "
                       "caller's" % (caller.entry, point, register))
    seen = set()
    while stack:
        node = stack.pop()
        if node in seen:
            continue
        seen.add(node)
        insn = caller.insns[node]
        value = immediate_load(insn, register)
        if value is not None:
            values.add(value)
            continue
        if writes_data_register(insn, register):
            unknown.append("%06X writes d%d with %s" % (node, register,
                                                         insn.op))
            continue
        if insn.flow in ("call", "callind"):
            unknown.append("a path back from %06X meets the call at %06X, "
                           "which may change d%d" % (point, node, register))
            continue
        if node == caller.entry:
            unknown.append("d%d at %06X is the caller's of %06X"
                           % (register, point, caller.entry))
        elif not preds[node]:
            unknown.append("a path back from %06X ends at %06X, which "
                           "nothing in %06X is known to reach"
                           % (point, node, caller.entry))
        stack.extend(preds[node])
    return values, unknown


def counter_values(info, counters):
    """{register: (sorted known low words, [reasons the value is not
    known])} for the caller-passed counters."""
    result = {}
    for register in sorted(counters):
        values = set()
        unknown = []
        points = entry_points(info.entry)
        if not points:
            unknown.append("the call graph records no caller of %06X"
                           % info.entry)
        for site, form in unanalysed_references(info.entry, info.rom):
            unknown.append("%s naming %06X at %06X lies outside every "
                           "analysed function, so the caller set is not "
                           "complete and d%d is not known"
                           % (form, info.entry, site, register))
        for caller_entry, point in points:
            try:
                caller = FunctionInfo(caller_entry,
                                      load_function(caller_entry), info.rom)
            except (VerifyError, KeyError, TypeError) as error:
                unknown.append("caller %06X cannot be decoded (%s)"
                               % (caller_entry, error))
                continue
            found, why = values_before(caller, point, register)
            values |= found
            unknown.extend(why)
        if len(values) > CALLER_VALUE_LIMIT:
            unknown.append("the callers load %d values, more than %d"
                           % (len(values), CALLER_VALUE_LIMIT))
            values = set(sorted(values)[:CALLER_VALUE_LIMIT])
        result[register] = (sorted(values), unknown)
    return result


def counter_lines(counter_facts):
    """One uncapped directed line per known caller value of each
    caller-passed counter."""
    return [[(1, register, value)]
            for register, (values, _unknown) in sorted(counter_facts.items())
            for value in values]


def counter_loop_masks(info, facts):
    """{register: bit mask of info.loops closed by the counter's dbf}; a
    counter loop past the 64th cannot be tracked, so the function is
    refused."""
    masks = {}
    for register, backs in sorted(facts["counters"].items()):
        mask = 0
        for index, (head, back) in enumerate(info.loops):
            if back not in backs:
                continue
            if index >= 64:
                raise VerifyError(
                    "caller_counter_loop_uncovered: d%d's loop at %06X is "
                    "loop %d, past the 64 the harness tracks"
                    % (register, head, index))
            mask |= 1 << index
        masks[register] = mask
    return masks


def caller_counter_unknown(facts):
    """Lines naming each caller-passed counter whose caller value the tool
    cannot read; any one refuses the function."""
    return ["counter d%d: %s" % (register, reason)
            for register, (_values, unknown)
            in sorted(facts["counter_values"].items())
            for reason in unknown]


def static_facts(info):
    infeasible = infeasible_branch_edges(info, info.rom)
    dead_insns, dead_edges = unreachable_parts(info, infeasible)
    classes, why = verify_loops.loop_classes(info, info.rom)
    counters = caller_counters(info)
    return {"infeasible": infeasible, "dead_insns": dead_insns,
            "dead_edges": dead_edges,
            "divides": divide_sites(info, info.rom),
            "counters": counters,
            "counter_values": counter_values(info, counters),
            "loop_classes": classes, "loop_classes_why": why}


def impossible_loop_counts(info, proofs, facts):
    """{head: set of per-run counts ("zero", "one", "many") no run of the
    original reaches}: the dbf proof's, and the abstract execution's."""
    impossible = {}
    for head, _back in info.loops:
        found = set()
        count, _reason = proofs.get(head, (None, ""))
        if count is not None and count >= 1:
            found.add("zero")
        if count is not None and count >= 2:
            found.add("one")
        classes = (facts["loop_classes"] or {}).get(head)
        if classes is not None:
            found |= set(verify_loops.CLASS_NAMES) - classes
        impossible[head] = found
    return impossible


def static_fact_lines(facts):
    lines = []
    for (source, target), reason in sorted(facts["infeasible"].items()):
        lines.append("edge %06X -> %06X infeasible (proven: %s)"
                     % (source, target, reason))
    for addr in sorted(facts["dead_insns"]):
        lines.append("instruction %06X unreachable (proven: only the "
                     "infeasible edges lead to it)" % addr)
    if facts["loop_classes"] is None:
        lines.append("loop counts: no abstract execution proof (%s)"
                     % facts["loop_classes_why"])
    else:
        for head, classes in sorted(facts["loop_classes"].items()):
            missing = [name for name in verify_loops.CLASS_NAMES
                       if name not in classes]
            if missing:
                lines.append(
                    "loop %06X: per-run count %s impossible (proven: the "
                    "abstract execution of the original from unknown "
                    "registers and RAM reaches only %s)"
                    % (head, "/".join(missing),
                       "/".join(name for name in verify_loops.CLASS_NAMES
                                if name in classes)))
    for register, backs in sorted(facts["counters"].items()):
        values, unknown = facts["counter_values"][register]
        lines.append("counter d%d (dbf at %s) comes from the caller: generated "
                     "and focused states and the tool's pair and relation "
                     "lines cap its low word at %d (0x%X); a tool line that "
                     "drew it above is rewritten and counted"
                     % (register, ",".join("%06X" % back for back in backs),
                        COUNTER_CAP, COUNTER_CAP))
        if values:
            lines.append("counter d%d: the callers load %s; one uncapped "
                         "directed line per value must produce a compared "
                         "state%s" % (
                             register, ",".join("0x%X" % value
                                                for value in values),
                             ", and each of its dbf loops must run above "
                             "0x%X in total in one run on one of them, "
                             "unperturbed and perturbed in full" % COUNTER_CAP
                             if max(values) > COUNTER_CAP else ""))
        for reason in unknown:
            lines.append("counter d%d: a caller's value is not known (%s); "
                         "the function is refused (caller_counter_unknown)"
                         % (register, reason))
    for site, source, proof in facts["divides"]:
        if proof is not None:
            lines.append("divide %06X: divisor proven nonzero (%s)"
                         % (site, proof))
        else:
            lines.append("divide %06X: divisor %s not proven nonzero; a "
                         "state with a zero divisor is required"
                         % (site, "d%d" % source if source >= 0
                            else "from memory"))
    return lines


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
READ_WIDTH = {1: (0xFF, DIR_DB), 2: (0xFFFF, DIR_DW),
              4: (0xFFFFFFFF, DIR_D32)}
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
    """Registers an operand's address is computed from."""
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
    """(registers, reads memory) of an operand's value."""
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
    """(registers, writes memory) of an operand written."""
    if operand is None:
        return 0, False
    if operand.mode == "dreg":
        return flow_d(operand.reg, size), False
    if operand.mode == "areg":
        return flow_a(operand.reg), False
    return 0, operand.mode in MEMORY_READ_MODES


def flow_groups(insn):
    """How one instruction moves values, for the harness's backward slice.

    Each group is (defined registers, defined flags, used registers, used
    flags, read events, write events): every location the group defines
    takes its value from every location it uses. Registers are bytes
    (d0..d7 then a0..a7, four bytes each, low byte first); read and write
    events are 0 (none), FLOW_ALL_EVENTS (every event of the instruction) or
    1 + the index of one event. A location an instruction may leave as it
    was is also among its uses, so that the slice never loses a source.
    Returns (groups, condition registers, condition flags, address
    registers, expected reads, expected writes)."""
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


def live_mask_lines(live):
    """The harness's live-out masks; without LIVE=1 the comparison at the
    return keeps every field (CASE_LIVE_ONLY 0)."""
    import liveness
    if live is None:
        return ["#define CASE_LIVE_ONLY 0"]
    data = ", ".join("0x%08Xu" % liveness.d_mask(live, register)
                     for register in range(8))
    address = ", ".join("0x%08Xu" % (0xFFFFFFFF if live & liveness.a_bit(
        register) else 0) for register in range(8))
    flags = ", ".join("1" if live & (1 << (32 + index)) else "0"
                      for index in range(5))
    return [
        "#define CASE_LIVE_ONLY 1",
        "static const uint32_t case_live_d[8] = { %s };" % data,
        "static const uint32_t case_live_a[8] = { %s };" % address,
        "static const uint8_t case_live_xnzvc[5] = { %s };" % flags,
    ]


def emit_case_header(path, info, fn, candidate, proofs, pool, fields,
                     live=None, extra_directed=(), coverage_only=False,
                     index_directed=()):
    lines = [
        "/* generated by tools/verify_leaf.py; do not edit */",
        "#define CASE_ENTRY 0x%06Xu" % fn,
        "#define CASE_COVERAGE_ONLY %d" % (1 if coverage_only else 0),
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
    facts = static_facts(info)
    impossible = impossible_loop_counts(info, proofs, facts)
    for name in verify_loops.CLASS_NAMES:
        flags = ["1" if name in impossible.get(head, ()) else "0"
                 for head, _back in info.loops]
        lines.append("static const uint8_t case_loop_proven_%s[%d] = { %s };"
                     % (name, max(1, len(flags)), ", ".join(flags) or "0"))
    lines.append("")
    lines.append("struct verify_divide { uint32_t site; int8_t source; "
                 "uint8_t proven; };")
    lines.append("#define CASE_DIVIDE_COUNT %d" % len(facts["divides"]))
    lines.append("static const struct verify_divide case_divides[%d] = {"
                 % max(1, len(facts["divides"])))
    for site, source, proof in facts["divides"] or [(0, -1, None)]:
        lines.append("  { 0x%06Xu, %d, %d }," % (site, source,
                                                  1 if proof else 0))
    lines.append("};")
    counter_facts = facts["counter_values"]
    lines.append("#define COUNTER_CAP 0x%Xu" % COUNTER_CAP)
    lines.append("struct verify_counter { uint8_t reg; uint8_t values; "
                 "uint8_t above_cap; uint64_t loops; };")
    lines.append("#define CASE_COUNTER_COUNT %d" % len(counter_facts))
    lines.append("static const struct verify_counter case_counters[%d] = {"
                 % max(1, len(counter_facts)))
    masks = counter_loop_masks(info, facts)
    for register, (values, _unknown) in sorted(counter_facts.items()):
        lines.append("  { %d, %d, %d, 0x%Xull }," % (
            register, len(values),
            1 if values and max(values) > COUNTER_CAP else 0,
            masks[register]))
    if not counter_facts:
        lines.append("  { 0, 0, 0, 0ull },")
    lines.append("};")
    lines.append("static const uint8_t case_edge_dead[%d] = { %s };"
                 % (max(1, len(info.edges)),
                    ", ".join("1" if edge in facts["dead_edges"] else "0"
                              for edge in info.edges) or "0"))
    lines.append("static const uint8_t case_insn_dead[%d] = { %s };"
                 % (max(1, len(info.addresses)),
                    ", ".join("1" if addr in facts["dead_insns"] else "0"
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
    required_counters = counter_lines(counter_facts)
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
                 % getattr(candidate, "writer_lines",
                           len(candidate.directed)))
    lines.append("")
    index_constraints = []
    index_entries = []
    for state in index_directed:
        first = len(index_constraints)
        index_constraints.extend(state)
        index_entries.append((first, len(state)))
    lines.append("static const struct directed_constraint "
                 "index_directed_constraints[%d] = {"
                 % max(1, len(index_constraints)))
    if index_constraints:
        for kind, reg, value in index_constraints:
            lines.append("  { %d, %d, 0x%08Xu }," % (kind, reg, value))
    else:
        lines.append("  { 0, 0, 0u },")
    lines.append("};")
    lines.append("static const struct directed_state "
                 "index_directed_states[%d] = {"
                 % max(1, len(index_entries)))
    if index_entries:
        for first, count in index_entries:
            lines.append("  { %d, %d }," % (first, count))
    else:
        lines.append("  { 0, 0 },")
    lines.append("};")
    lines.append("#define INDEX_DIRECTED_STATE_COUNT %d" % len(index_entries))
    lines.append("")
    lines.extend(live_mask_lines(live))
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


READABILITY_ERRORS = ("R1", "R2", "R3", "R4", "R5", "R6", "R10", "R11", "R12")
READABILITY_WARNINGS = ("R7", "R8", "R9")
GENERIC_NUMBERS = frozenset({
    0, 1, 2, 3, 4, 7, 8, 15, 16, 24, 31, 32, 0x7F, 0x80, 0xFF, 0x7FFF,
    0x8000, 0xFFFF, 0xFF00, 0xFFFFFF, 0xFFFF0000, 0xFFFFFF00, 0x7FFFFFFF,
    0x80000000, 0xFFFFFFFF,
})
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


def argument_problem(tokens):
    for position, token in enumerate(tokens):
        if token.kind == "num":
            continue
        if token.text in ("(", ")", "+"):
            continue
        if token.text == "*":
            before = tokens[position - 1] if position > 0 else None
            after = tokens[position + 1] if position + 1 < len(tokens) else None
            if before is None or after is None or not (
                    before.kind in ("num", "id") or before.text == ")") or \
                    not (after.kind in ("num", "id") or after.text == "("):
                return "a dereference or unary *"
            continue
        if token.kind == "id":
            if token.text in C_KEYWORDS or token.text in TYPE_WORDS:
                return "the keyword %s" % token.text
            if position + 1 < len(tokens) and \
                    tokens[position + 1].text == "(":
                return "the call %s(...)" % token.text
            if position > 0 and tokens[position - 1].text in ("->", "."):
                return "a field access"
            if token.text.startswith("__") or token.text.startswith("_X"):
                return "the reserved identifier %s" % token.text
            continue
        return "the token %s" % token.text
    return None


def readability_findings(source, insn_count, names, translated_body, fn,
                         folded=(), data_defines=frozenset()):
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
        exits = sum(1 for token in code
                    if token.text in ("m68k_rts", "m68k_jump_to"))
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
    for index, token in enumerate(code):
        if token.kind != "id" or token.text not in ("CHARGE", "SYNC"):
            continue
        if index + 1 >= len(code) or code[index + 1].text != "(":
            continue
        arguments, _end = call_arguments(code, index + 1)
        for argument in arguments:
            problem = argument_problem(argument)
            if problem is not None:
                add("R12", "line %d: the %s argument uses %s; only integer "
                    "literals, +, *, parentheses and plain local variable "
                    "names are allowed" % (token.line, token.text, problem))
                break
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


def jump_out_table_errors(source, info):
    """Static check before any state runs: every literal target of
    m68k_jump_to is an entry in the generated function table."""
    try:
        tokens = lex_c(mask_c(source), strict=False)
    except LintError:
        return []
    errors = []
    entry_set = function_table_entries()
    index = 0
    while index < len(tokens):
        token = tokens[index]
        if token.text in ALLOWED_JUMP_OUT and index + 1 < len(tokens) \
                and tokens[index + 1].text == "(":
            arguments, _end = call_arguments(tokens, index + 1)
            if len(arguments) >= 2:
                target = literal_value(arguments[1])
                if target is not None:
                    target &= 0xFFFFFF
                    if target not in entry_set:
                        errors.append(
                            "static check: jump-out target %06X is not an "
                            "entry in the function table" % target)
        index += 1
    return errors


def static_verification(candidate, info, fn, work, skip_lint=False):
    include_dir, copy = prepare_isolation(work, candidate)
    headers = load_header_info(include_dir)
    table_errors = jump_out_table_errors(candidate.source, info)
    if table_errors:
        raise VerifyError("; ".join(table_errors))
    errors = []
    if not skip_lint:
        try:
            errors.extend(lint_raw(candidate.source, fn, candidate.sync,
                                   headers, info))
        except LintError as error:
            errors.append(str(error))
        if errors:
            raise VerifyError("lint: " + "; ".join(errors))
    try:
        expanded = preprocess(copy, include_dir)
    except VerifyError as error:
        raise VerifyError("the candidate does not preprocess:\n%s" % error)
    if not skip_lint:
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
    hand_literals = hand_seed_literals(expanded, copy)
    folded_lint = folded_constants(
        expanded, copy, ("SYNC", "CHARGE", "m68k_sync_point", "m68k_charge",
                         "m68k_refresh_skip"))
    folded_seed = folded_constants(
        expanded, copy, ("CHARGE", "m68k_charge", "m68k_refresh_skip"))
    objects, lines = check_candidate_objects(work, fn, copy, include_dir)
    return (objects, lines, proofs, include_dir, hand_literals,
            folded_lint, folded_seed)


NAMES_ORIGIN = "-"


def check_label(label):
    if not re.fullmatch(r"[A-Za-z0-9_.-]*", label) or label.startswith(".") \
            or label in ("cache", "translation", "include", "source"):
        raise VerifyError("--label may hold only letters, digits, '_', '-' "
                          "and '.', must not start with '.' and must not be "
                          "cache, translation, include or source")
    return label


def verify(args, skip_lint=False):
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
    mode = {"live": None, "text": ""}

    def finish(ok, reason, detail=()):
        elapsed = time.monotonic() - started
        peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
        lines.extend(detail)
        lines.append("elapsed=%.2fs peak_rss_kb=%d" % (elapsed, peak))
        if ok:
            last = ("PASS: verify-leaf FN=%06X states=%d coverage=%d/%d "
                    "edges=%d/%d rarest_edge=%d seed=%s source=%s "
                    "hand_seeds=%d directed_pairs=%d/%d "
                    "relational=%d/%d directed_infeasible=%d/%d "
                    "exits=%s exit_states=%s jump_targets=%s"
                    % (fn, ok["valid"], ok["insns"], ok["insns_total"],
                       ok["edges"], ok["edges_total"], ok["rarest"],
                       seed_label, digest["source"],
                       digest.get("hand_seeds", 0),
                       *digest.get("directed_pairs", (0, 0)),
                       *digest.get("relational", (0, 0)),
                       *digest.get("infeasible", (0, 0)),
                       ok["exits"], ok["exit_states"],
                       ok["jump_targets"]))
            if ok["zero_divisors"] != "0/0":
                last += " zero_divisors=%s divide_seeded=%s" % (
                    ok["zero_divisors"], ok["divide_seeded"])
            if digest.get("counter_lines"):
                last += " caller_counter_lines=%d" % digest["counter_lines"]
            last += " original_no_return=%s" % ok["original_no_return"]
            last += " perturbed=%s perturb_truncated=%s" % (
                ok["perturbed"], ok["perturb_truncated"])
            if ok["unreachable"]:
                last += " proven_infeasible_edges=%d" % ok["unreachable"]
            if digest.get("debt"):
                last += " readability_debt=%s" % ",".join(digest["debt"])
            if mode["live"] is not None:
                last += " mode=live %s" % mode["text"]
            if skip_lint:
                last += " lint=skipped"
            last += (" equal_on=sampled_states (not a proof: a difference "
                     "confined to input values the generator does not "
                     "produce is not ruled out)")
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
        problem, verdict = hardware_problem(fn)
        lines.append("hardware=%s" % verdict)
        if problem is not None:
            raise VerifyError(problem)
        if args.live:
            mode["live"], reason = exit_liveness(fn)
            mode["text"] = live_text(mode["live"])
            lines.append("mode=live %s live_reason=%s"
                         % (mode["text"], reason))
        else:
            lines.append("mode=exact")
        candidate = load_candidate(
            fn, len(rom),
            directory=os.path.abspath(args.candidate) if args.candidate
            else None,
            source=args.source, meta=args.meta, states=args.states_file,
            sync=args.sync)
        if (candidate.mode == "live") != bool(args.live):
            raise VerifyError(
                "meta.txt declares mode=%s but the run is %s: a candidate "
                "written against the live-out mask runs with LIVE=1 and says "
                "mode=live in meta.txt, any other runs without both"
                % (candidate.mode, "LIVE=1" if args.live else "exact"))
        digest["source"] = sha256_text(candidate.source)[:16]
        lines.append("candidate=%s" % candidate.source_path)
        lines.append("source_sha256=%s" % sha256_text(candidate.source))
        body, source_path, source_kind, info = analyse_original(
            fn, info, work)
        (objects, object_lines, proofs, include_dir, hand_literals,
         folded_lint, folded_seed) = static_verification(
             candidate, info, fn, work, skip_lint=skip_lint)
        _translated, translated_costs = translated_number_sets(body, fn)
        seed_literals = set(hand_literals)
        for record in folded_seed:
            if record["d1_context"] and costs_only_plus(
                    record["tokens"], translated_costs):
                continue
            seed_literals.add(record["value"])
        hand_seed_values = {(value + delta) & 0xFFFFFFFF
                            for value in seed_literals
                            for delta in (-1, 0, 1)}
        digest["hand_seeds"] = len(hand_seed_values)
        if skip_lint:
            digest["names"] = ()
        else:
            digest["names"] = names_identity_lines(candidate.source,
                                                   include_dir)
            lines.extend(digest["names"])
        if skip_lint:
            readability = {"lines": [], "failure": False, "debt": ()}
        else:
            with open(os.path.join(include_dir, "names.h"), "r",
                      encoding="utf-8") as handle:
                findings = readability_findings(
                    candidate.source, len(info.addresses),
                    NamesView(handle.read()), body, fn, folded_lint,
                    r4_data_defines(fn))
            readability = readability_verdict(fn, candidate, findings)
            lines.extend(readability["lines"])
        lines.extend(object_lines)
        lines.extend(static_fact_lines(static_facts(info)))
        for head, (count, reason) in sorted(proofs.items()):
            lines.append("loop %06X: %s%s" % (
                head, "count proven, " if count is not None
                else "count not proven, ", reason))
        pool = constant_pool(info, seed_literals, seed)
        (pair_states, rel_states, pair_counts,
         rel_counts) = directed_seed_states(info, seed_literals, pool, seed)
        digest["directed_pairs"] = pair_counts
        digest["relational"] = rel_counts
        generated_directed = pair_states + rel_states
        candidate.writer_lines = len(candidate.directed)
        unknown_counters = caller_counter_unknown(static_facts(info))
        if unknown_counters:
            return finish(False, "caller_counter_unknown", unknown_counters)
        if generated_directed and args.directed_variants > 0:
            candidate.directed = [
                state for _ in range(args.directed_variants)
                for state in candidate.directed]
            harness_directed_variants = 1
        else:
            harness_directed_variants = args.directed_variants
        fields = cpu_struct_fields(os.path.join(work, "include", "m68k.h"))
        index_directed = [info.jump_directed[key]
                          for key in sorted(info.jump_directed)]
        emit_case_header(os.path.join(work, "case_data.h"), info, fn,
                         candidate, proofs, pool, fields, mode["live"],
                         generated_directed, index_directed=index_directed)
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
                binary, seed, hidden, args.states, harness_directed_variants,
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
            if readability["failure"] and \
                    "readability: errors R11" in readability["lines"]:
                return finish(False, "readability", readability["lines"])
            detail = [line for line in output.splitlines()
                      if not line.startswith("RESULT ")]
            return finish(False, fields.get("reason", "comparison failed"),
                          detail[:300])
        if not summaries:
            lines.extend(line for line in output.splitlines()
                         if not line.startswith("RESULT "))
            tool_lines = re.search(
                r"^directed tool lines=(\d+) infeasible=(\d+) "
                r"caller_counter_lines=(\d+)$",
                output, re.M)
            if tool_lines:
                digest["counter_lines"] = int(tool_lines.group(3))
                digest["infeasible"] = (int(tool_lines.group(2)),
                                        int(tool_lines.group(1)))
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
        "exits": first.get("exits", "0/0"),
        "exit_states": first.get("exit_states", "0"),
        "jump_targets": first.get("jump_targets", "0/0"),
        "zero_divisors": first.get("zero_divisors", "0/0"),
        "divide_seeded": first.get("divide_seeded", "0"),
        "original_no_return": first.get("original_no_return", "0"),
        "perturbed": first.get("perturbed", "0"),
        "perturb_truncated": first.get("perturb_truncated", "0"),
        "unreachable": int(first.get("unreachable", "0")),
    }
    digest["debt"] = readability["debt"]
    return finish(counts, "", ())


def verify_comparison_only(fn, directory, states=DEFAULT_STATES, seed=11,
                           label="seed-compare"):
    args = argparse.Namespace(
        fn="%06X" % fn, states=states, seed=seed, candidate=directory,
        source=None, meta=None, states_file=None, sync=None, label=label,
        live=False, directed_variants=DEFAULT_DIRECTED_VARIANTS)
    return verify(args, skip_lint=True)


LIVENESS_TABLE = os.path.join(GEN, "liveness.txt")
def liveness_inputs():
    return [FUNCTIONS_JSON,
            os.path.join(ROOT, "build", "analysis", "callgraph.json"),
            os.path.join(TOOLS, "liveness.py"),
            os.path.join(DB, "indirect.txt")] + sorted(
                glob.glob(os.path.join(ROOT, "build", "gen", "gen_[0-9]*.c"))
                or [os.path.join(ROOT, "build", "gen", "gen_0.c")])


def live_text(live):
    import liveness
    return "live=%s" % liveness.format_bits(live)


def liveness_table():
    """build/gen/liveness.txt, rebuilt first when missing or older than its
    inputs (the make rule `liveness` does the same)."""
    import liveness
    inputs = liveness_inputs()
    missing = [path for path in inputs if not os.path.exists(path)]
    if missing:
        raise VerifyError("the liveness table needs %s (run ./dev liveness)"
                          % ", ".join(os.path.relpath(path, ROOT)
                                      for path in missing))
    stamp = (os.path.getmtime(LIVENESS_TABLE)
             if os.path.exists(LIVENESS_TABLE) else -1)
    if any(os.path.getmtime(path) > stamp for path in inputs):
        result = subprocess.run(
            [sys.executable, os.path.join(TOOLS, "liveness.py"), "table"],
            cwd=ROOT, capture_output=True, text=True)
        if result.returncode != 0:
            raise VerifyError("liveness table failed: %s"
                              % (result.stdout + result.stderr).strip()
                              .splitlines()[-1:])
    return liveness.read_table(LIVENESS_TABLE)


def hardware_table():
    return {entry: row[3] for entry, row in liveness_table().items()}


def hardware_problem(fn):
    """A function whose data accesses reach C00000-DFFFFF on some caller's
    path (tools/liveness.py, hw=yes) cannot be accepted here: the harness
    has no hardware, so a deferred port access would pass unseen and fail
    only in the game (DEFER VIOLATION)."""
    verdict = hardware_table().get(fn, "unknown")
    if not verdict.startswith("yes"):
        return None, verdict
    sites, _, why = verdict[len("yes:"):].partition("(")
    return ("hardware: %s may access C00000-DFFFFF (%s); the leaf verifier "
            "has no hardware and the game would defer the access, so this "
            "function is outside the leaf verifier (strong tier: hardware "
            "accesses are sync points, docs/DESIGN.md section 5)"
            % (sites, why.rstrip(")").replace("_", " "))), verdict


def exit_liveness(fn):
    """The live-out mask of FN from the generated table; LIVE=1 rebuilds a
    missing or stale table (./dev liveness) before using it."""
    import liveness
    table = liveness_table()
    if fn not in table:
        raise VerifyError("%06X is not in the liveness table" % fn)
    live, _written, reason, _hardware = table[fn]
    return live | liveness.A7, reason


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


def eligible_entries(rom):
    rows, _count, _total, _callers = collect_eligible(rom)
    return sorted(entry for entry, _info, _record in rows)


# Review 0006, verdict: size ceilings per tier. "pilot" also wants a function
# a movie executes and no stub; "weak" wants every loop count proven.
TIERS = {
    "pilot": {"insns": 12, "sync": 0, "loops": 0, "bases": 1,
              "executed": True, "stubs": False, "proven_loops": True,
              "hardware": False},
    "weak": {"insns": 30, "sync": 2, "loops": 1, "bases": None,
             "executed": False, "stubs": True, "proven_loops": True,
             "hardware": False},
    "strong": {"insns": 80, "sync": 8, "loops": None, "bases": None,
               "executed": False, "stubs": True, "proven_loops": False,
               "hardware": True},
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
        "executed": False, "stubs": True, "proven_loops": False,
        "hardware": True}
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
    if not limits["hardware"] and shape["hardware"] != "no":
        return "hardware"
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
        or limits["executed"] or not limits["stubs"] \
        or not limits["hardware"]
    hardware = hardware_table() if filtering else {}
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
                "hardware": hardware.get(entry, "unknown").split(":")[0],
            }
            if tier_problem(limits, shape) is not None:
                continue
            extra = " sync=%s bases=%d movies=%s hw=%s" % (
                "?" if shape["sync"] is None else shape["sync"],
                shape["bases"], ",".join(shape["movies"]) or "none",
                shape["hardware"])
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


def _machine_ready():
    import shutil as _shutil
    started = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    while (_shutil.which("pgrep") and (
            subprocess.run(["pgrep", "-f", "tools/[t]est_suite.py"],
                           stdout=subprocess.DEVNULL).returncode == 0 or
            subprocess.run(["pgrep", "-f", "tests/play/[c]heck_play"],
                           stdout=subprocess.DEVNULL).returncode == 0)):
        time.sleep(30)
    while True:
        text = subprocess.run(["free", "-m"], capture_output=True,
                              text=True).stdout
        for line in text.splitlines():
            if line.startswith("Mem:"):
                available = int(line.split()[6])
                if available > 3000:
                    log = os.environ.get("JUMP_COVERAGE_WAIT_LOG")
                    if log:
                        with open(log, "a", encoding="utf-8") as handle:
                            handle.write("wait_start=%s wait_end=%s "
                                         "available=%d\n"
                                         % (started,
                                            time.strftime("%Y-%m-%dT%H:%M:%S%z"),
                                            available))
                    return True
                break
        time.sleep(60)


def measure_jump_coverage(fn, states, seed, label="jump-coverage"):
    work = os.path.join(WORK_ROOT, "%06X" % fn, label)
    os.makedirs(work, exist_ok=True)
    rom = read_rom()
    record = load_function(fn)
    if record is None:
        raise VerifyError("not a function in the analysis")
    info = FunctionInfo(fn, record, rom)
    if not info.ok:
        raise VerifyError("not eligible: %s" % "; ".join(info.reasons))
    body, source_path = find_original(fn, info)
    if body is None:
        raise VerifyError("cannot find the translated body")
    proofs = prove_loop_counts(info)
    pool = constant_pool(info, (), seed)
    candidate = type("CoverageCandidate", (), {"sync": (), "directed": []})()
    fields = cpu_struct_fields(os.path.join(PLATFORM, "m68k.h"))
    index_directed = [info.jump_directed[key]
                      for key in sorted(info.jump_directed)]
    emit_case_header(os.path.join(work, "case_data.h"), info, fn, candidate,
                     proofs, pool, fields, None, (), coverage_only=True,
                     index_directed=index_directed)
    emit_original(os.path.join(work, "original.c"), body)
    binary = build_harness(work, fn, None, False)
    marker, output = run_harness(
        binary, seed, False, states, 0, min_edge_states(states), False)
    line = next((item for item in output.splitlines()
                 if item.startswith("JUMPCOVERAGE ")), "")
    if not line:
        raise VerifyError("coverage harness produced no JUMPCOVERAGE line:\n%s"
                          % output[-2000:])
    fields = dict(re.findall(r"(\w+)=(\S+)", line))
    seen, total = (int(part) for part in fields["jump_targets"].split("/"))
    outside, exit_states = (int(part)
                            for part in fields["outside_target_states"].split("/"))
    counted = int(fields["states"])
    result = ("fn=%06X site=%s jump_targets=%d/%d outside_target_states=%d/%d "
              "states=%d" % (fn, fields["site"], seen, total, outside,
                             exit_states, counted))
    return result, seen, total, counted


def jump_coverage(args):
    rom = read_rom()
    fns = []
    if args.all_recovered:
        rows, _count, _total, _callers = collect_eligible(rom)
        fns.extend(entry for entry, info, _record in rows
                   if any(info.computed_targets.values()))
    for item in args.fn or ():
        for piece in item.split(","):
            if piece.strip():
                fns.append(address(piece.strip()))
    wanted = []
    seen = set()
    for fn in fns:
        if fn not in seen:
            seen.add(fn)
            wanted.append(fn)
    if args.shard:
        index_text, count_text = args.shard.split("/")
        index, count = int(index_text), int(count_text)
        if count < 1 or not 0 <= index < count:
            raise VerifyError("bad shard %r" % args.shard)
        wanted = [fn for position, fn in enumerate(wanted)
                  if position % count == index]
    if not wanted:
        raise VerifyError("jump-coverage wants --fn or --all-recovered")
    counts = {"full": 0, "partial": 0, "none": 0, "states": 0}
    for position, fn in enumerate(wanted):
        if args.wait_machine:
            if position:
                time.sleep(3)
            _machine_ready()
        seed = args.seed if args.seed is not None else CHECK_SEED_BASE + fn
        line, seen_count, total, counted = measure_jump_coverage(
            fn, args.states, seed, args.label)
        print(line, flush=True)
        if seen_count == total:
            counts["full"] += 1
        elif seen_count == 0:
            counts["none"] += 1
        else:
            counts["partial"] += 1
        counts["states"] += counted
    print("jump-coverage functions=%d full=%d partial=%d none=%d states=%d"
          % (len(wanted), counts["full"], counts["partial"], counts["none"],
             counts["states"]))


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
                   "readability", "live", "omits", "live_flag", "dead_flag",
                   "lint_skipped", "shows_exit_states", "shows_jump_targets"}


def omitted_flags_verdict(case):
    """A LIVE fixture names the flags its C leaves unset (`omits=XNZVC`);
    the current liveness table, not the fixture, says which of them are
    dead. None when every omitted flag is dead (the run must PASS), else
    the regex of the FAIL line the live ones must cause."""
    import liveness
    live, _reason = exit_liveness(case["fn"])
    omitted = case["omits"].lower()
    live_omitted = [flag for flag in omitted
                    if live & liveness.parse_bits(flag.upper())]
    if len(live_omitted) == len(omitted):
        raise VerifyError("fixture %s: every flag it omits (%s) is live at "
                          "%06X in the liveness table, so it no longer tests "
                          "LIVE mode; pick a function with a dead flag"
                          % (case["name"], case["omits"], case["fn"]))
    if not live_omitted:
        return None
    return r"seed=\d+ flag_[%s]$" % "".join(live_omitted)


def check_table_flags(case):
    import liveness
    live, _reason = exit_liveness(case["fn"])
    for key, want_live in (("live_flag", True), ("dead_flag", False)):
        for letter in case.get(key, "").lower():
            is_live = bool(live & liveness.parse_bits(letter.upper()))
            if is_live != want_live:
                raise VerifyError(
                    "fixture %s: the liveness table says flag %s is %s at "
                    "%06X, so it no longer tests LIVE mode"
                    % (case["name"], letter.upper(),
                       "live" if is_live else "dead", case["fn"]))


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


def exit_states_outcome(case, label, last):
    result = os.path.join(WORK_ROOT, "%06X" % case["fn"], label, "result.txt")
    try:
        with open(result, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except OSError:
        return "no result.txt"
    counts = []
    for build in ("O2", "O1+ubsan+asan"):
        prefix = "build %s: " % build
        line = next((item for item in lines if item.startswith(prefix)), "")
        match = re.search(r"\bexit_states=(\d+)\b", line)
        if match is None:
            return "build %s has no exit_states" % build
        counts.append(int(match.group(1)))
    if any(count <= 0 for count in counts):
        return "exit_states on the builds is %s, expected above 0 on both" \
            % counts
    match = re.search(r"\bexit_states=(\d+)\b", last)
    if match is None or int(match.group(1)) <= 0:
        return "the PASS line has no positive exit_states: %s" % last
    return None


def jump_targets_outcome(case, label, last):
    result = os.path.join(WORK_ROOT, "%06X" % case["fn"], label, "result.txt")
    try:
        with open(result, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
    except OSError:
        return "no result.txt"
    for build in ("O2", "O1+ubsan+asan"):
        prefix = "build %s: " % build
        line = next((item for item in lines if item.startswith(prefix)), "")
        match = re.search(r"\bjump_targets=(\d+)/(\d+)\b", line)
        if match is None:
            return "build %s has no jump_targets" % build
        seen, total = int(match.group(1)), int(match.group(2))
        if total <= 0 or seen != total:
            return "build %s jump_targets=%d/%d, expected all taken" % (
                build, seen, total)
    match = re.search(r"\bjump_targets=(\d+)/(\d+)\b", last)
    if match is None or int(match.group(2)) <= 0 \
            or match.group(1) != match.group(2):
        return "the PASS line does not show every jump target taken: %s" % last
    return None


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
    if not agreed and wanted != "R11":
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
    if case.get("live") == "1":
        command.append("--live")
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


def check_stub_control(accepted_cases):
    """The exit stub must end the original run: with the stub left as a plain
    return, the jump fixture must fail with exit_kind."""
    global TEST_DIR
    case = next((item for item in accepted_cases
                 if item["name"] == "exit_jump_012062"), None)
    if case is None:
        return ["fixture exit_jump_012062 is missing"], ""
    directory = os.path.join(WORK_ROOT, "check-stub-control")
    os.makedirs(directory, exist_ok=True)
    with open(os.path.join(TEST_DIR, "harness.c"), "r",
              encoding="utf-8") as handle:
        text = handle.read()
    pattern = re.compile(
        r"_Noreturn void verify_leaf_original_exit\(struct cpu \*c, "
        r"uint32_t target\)\n\{.*?\n\}", re.S)
    replacement = (
        "void verify_leaf_original_exit(struct cpu *c, uint32_t target)\n"
        "{\n  (void)record_original_exit;\n  (void)c;\n  (void)target;\n}")
    modified, count = pattern.subn(replacement, text, count=1)
    if count != 1:
        return ["harness.c does not hold the original-exit stub"], ""
    with open(os.path.join(directory, "harness.c"), "w",
              encoding="utf-8", newline="\n") as handle:
        handle.write(modified)
    args = argparse.Namespace(
        fn="%06X" % case["fn"], states=case["states"], seed=case["seed"],
        candidate=case["directory"], source=None, meta=None, states_file=None,
        sync=None, label="check-stub-control", live=False,
        directed_variants=DEFAULT_DIRECTED_VARIANTS)
    import contextlib
    import io
    buffer = io.StringIO()
    saved = TEST_DIR
    TEST_DIR = directory
    try:
        with contextlib.redirect_stdout(buffer):
            code = verify(args)
    finally:
        TEST_DIR = saved
    lines = [line for line in buffer.getvalue().splitlines()
             if line.startswith(("PASS:", "FAIL:"))]
    last = lines[-1] if lines else ""
    if code == 0 or not last.startswith("FAIL:"):
        return ["the stub control did not fail: %r" % last], last
    if not re.search(r"seed=\d+ exit_kind$", last):
        return ["the stub control failed for the wrong reason: %r" % last], last
    return [], last


def run_control_verify(case, label, test_dir=None, states=None, candidate=None):
    global TEST_DIR
    args = argparse.Namespace(
        fn="%06X" % case["fn"],
        states=case["states"] if states is None else states,
        seed=case["seed"],
        candidate=candidate or case["directory"],
        source=None, meta=None, states_file=None, sync=None,
        label=label, live=False,
        directed_variants=DEFAULT_DIRECTED_VARIANTS)
    import contextlib
    import io
    buffer = io.StringIO()
    saved = TEST_DIR
    if test_dir is not None:
        TEST_DIR = test_dir
    try:
        with contextlib.redirect_stdout(buffer):
            code = verify(args)
    finally:
        TEST_DIR = saved
    lines = [line for line in buffer.getvalue().splitlines()
             if line.startswith(("PASS:", "FAIL:"))]
    return code, (lines[-1] if lines else ""), buffer.getvalue()


def scratch_harness(directory, edits):
    global TEST_DIR
    os.makedirs(directory, exist_ok=True)
    with open(os.path.join(TEST_DIR, "harness.c"), "r",
              encoding="utf-8") as handle:
        text = handle.read()
    for old, new in edits:
        if text.count(old) != 1:
            return None
        text = text.replace(old, new, 1)
    with open(os.path.join(directory, "harness.c"), "w",
              encoding="utf-8", newline="\n") as handle:
        handle.write(text)
    return directory


def check_computed_exit_control(accepted_cases):
    case = next((item for item in accepted_cases
                 if item["name"] == "jump_table_035822"), None)
    if case is None:
        return ["fixture jump_table_035822 is missing"], ""
    old = (
        "static int computed_exit_site(uint32_t site)\n"
        "{\n"
        "  for (int index = 0; index < CASE_EXIT_COUNT; index++) {\n"
        "    if (case_exits[index].kind == EXIT_COMPUTED\n"
        "        && case_exits[index].site == site)\n"
        "      return 1;\n"
        "  }\n"
        "  return 0;\n"
        "}")
    new = (
        "static int computed_exit_site(uint32_t site)\n"
        "{\n"
        "  (void)site;\n"
        "  return 0;\n"
        "}")
    directory = scratch_harness(
        os.path.join(WORK_ROOT, "check-computed-exit-control"),
        [(old, new)])
    if directory is None:
        return ["harness.c does not hold computed_exit_site"], ""
    code, last, _output = run_control_verify(
        case, "check-computed-exit-control", test_dir=directory, states=20)
    if code == 0 or not last.startswith("FAIL:") \
            or not last.endswith("not_enough_valid_states"):
        return ["with computed exit recognition absent the fixture did not "
                "fail as invalid: %r" % last], last
    return [], last


def check_computed_target_control(mutant_cases):
    case = next((item for item in mutant_cases
                 if item["name"] == "jump-wrong-index-035822"), None)
    if case is None:
        return ["mutant jump-wrong-index-035822 is missing"], ""
    old = "  if (g_run[0].exit_target != g_run[1].exit_target) {"
    new = "  if (0) {"
    directory = scratch_harness(
        os.path.join(WORK_ROOT, "check-computed-target-control"),
        [(old, new)])
    if directory is None:
        return ["harness.c does not hold the exit target comparison"], ""
    code, last, _output = run_control_verify(
        case, "check-computed-target-control", test_dir=directory,
        states=4000)
    if code != 0 or not last.startswith("PASS:"):
        return ["with the exit target comparison absent the wrong-index "
                "mutant did not pass: %r" % last], last
    return [], last


def check_jump_targets_control(accepted_cases):
    case = next((item for item in accepted_cases
                 if item["name"] == "jump_table_035822"), None)
    if case is None:
        return ["fixture jump_table_035822 is missing"], ""
    old = (
        "  for (int target = 0; target < CASE_JUMP_TARGET_COUNT; target++) {\n"
        "    if (g_jump_target_seen[target]) continue;\n"
        "    printf(\"uncovered jump target %06\" PRIX32 \" -> %06\" PRIX32 "
        "\"\\n\",\n"
        "           case_jump_targets[target].site, "
        "case_jump_targets[target].target);\n"
        "    failures = 1;\n"
        "  }")
    if old.count("uncovered jump target") != 1:
        return ["coverage check text malformed"], ""
    new = "  (void)g_jump_target_seen;"
    loop_old = ("  for (long line = 0; line < INDEX_DIRECTED_STATE_COUNT; "
                "line++) {")
    loop_new = ("  for (long line = 0; line < INDEX_DIRECTED_STATE_COUNT; "
                "line++) {\n    (void)line;\n    break;")
    skip = scratch_harness(
        os.path.join(WORK_ROOT, "check-jump-targets-control-skip-index"),
        [(loop_old, loop_new)])
    if skip is None:
        return ["harness.c does not hold the index directed state loop"], ""
    directory = scratch_harness(
        os.path.join(WORK_ROOT, "check-jump-targets-control"),
        [(loop_old, loop_new), (old, new)])
    if directory is None:
        return ["harness.c does not hold the jump target coverage check"], ""
    code, last, _output = run_control_verify(
        case, "check-jump-targets-control-pristine", test_dir=skip, states=2)
    if code == 0 or not last.startswith("FAIL:") \
            or not last.endswith("coverage"):
        return ["with the jump target coverage check present, two states "
                "did not fail coverage: %r" % last], last
    code, last, _output = run_control_verify(
        case, "check-jump-targets-control-absent", test_dir=directory,
        states=2)
    if code != 0 or not last.startswith("PASS:"):
        return ["with the jump target coverage check absent, two states "
                "did not pass: %r" % last], last
    return [], last


def check_divide_proof_control(accepted_cases):
    case = next((item for item in accepted_cases
                 if item["name"] == "divide_by_zero_055CC6"), None)
    if case is None:
        return ["fixture divide_by_zero_055CC6 is missing"], ""
    old = "    if (divide >= 0 && case_divides[divide].proven) {"
    new = "    if (divide >= 0) {"
    directory = scratch_harness(
        os.path.join(WORK_ROOT, "check-divide-proof-control"), [(old, new)])
    if directory is None:
        return ["harness.c does not hold the proven-divisor check"], ""
    code, last, _output = run_control_verify(
        case, "check-divide-proof-control", test_dir=directory, states=2000)
    if code == 0 or not last.startswith("FAIL:") \
            or not last.endswith("proof_contradicted"):
        return ["with every divisor taken as proven nonzero, the zero-divisor "
                "states of 055CC6 did not fail proof_contradicted: %r"
                % last], last
    return [], last


def check_perturbed_lines_control(accepted_cases):
    """Without the perturbed pass a counter line fails, and without the
    replicas' alternation a writer line fails: both checks are live."""
    cases = {item["name"]: item for item in accepted_cases}
    counter_case = cases.get("caller_counter_values_062186")
    writer_case = cases.get("counted_loop")
    if counter_case is None or writer_case is None:
        return ["fixture caller_counter_values_062186 or counted_loop is "
                "missing"], ""
    results = []
    for case, label, old, new, reason in (
            (counter_case, "check-perturbed-lines-control-counter",
             "    for (int pass = 0; pass < 2; pass++) {",
             "    for (int pass = 0; pass < 1; pass++) {",
             "counter_line_unperturbed"),
            (writer_case, "check-perturbed-lines-control-writer",
             "      if (is_writer_line)\n"
             "        low ^= (uint64_t)((line / (DIRECTED_WRITER_LINE_COUNT\n"
             "                                   ? DIRECTED_WRITER_LINE_COUNT "
             ": 1)) & 1);",
             "      (void)is_writer_line;",
             "writer_line_unperturbed")):
        directory = scratch_harness(os.path.join(WORK_ROOT, label),
                                    [(old, new)])
        if directory is None:
            return ["harness.c does not hold %r" % old.strip()], ""
        code, last, _output = run_control_verify(case, label,
                                                 test_dir=directory)
        if code == 0 or not last.endswith(reason):
            return ["with %r removed, %s did not fail %s: %r"
                    % (old.strip(), case["name"], reason, last)], last
        results.append(last)
    return [], " / ".join(results)


PERTURB_BUDGET_TEST = (
    "  if (run->perturb_work + step > PERTURB_WORK_BUDGET) {")
PERTURB_CONTROL_PROTOTYPE = (
    "static int is_uncapped_line(uint64_t token);\n"
    "static void perturb_at_sync(struct side_run *run, size_t index,")


def perturb_cut_edits(uncapped):
    """Harness edits that cut short the perturbation of only the uncapped
    lines (UNCAPPED) or of only the ordinary states, at their first
    perturbed sync point."""
    return [("static void perturb_at_sync(struct side_run *run, size_t index,",
             PERTURB_CONTROL_PROTOTYPE),
            (PERTURB_BUDGET_TEST,
             "  if (%sis_uncapped_line(g_perturb_token)\n"
             "      || run->perturb_work + step > PERTURB_WORK_BUDGET) {"
             % ("" if uncapped else "!"))]


def run_planted_controls(accepted_cases, runs, states_lines=None):
    """Each run: a scratch harness with EDITS must make fixture NAME fail
    REASON, or pass when REASON is None. With STATES_LINES the fixture runs
    from a scratch copy whose states.txt holds those lines."""
    cases = {item["name"]: item for item in accepted_cases}
    results = []
    for name, label, edits, reason, why in runs:
        case = cases.get(name)
        if case is None:
            return ["fixture %s is missing" % name], ""
        directory = scratch_harness(os.path.join(WORK_ROOT, label), edits)
        if directory is None:
            return ["harness.c does not hold the text %s edits" % label], ""
        candidate = None
        if states_lines is not None:
            candidate = os.path.join(WORK_ROOT, label, "candidate")
            if os.path.isdir(candidate):
                shutil.rmtree(candidate)
            shutil.copytree(case["directory"], candidate)
            with open(os.path.join(candidate, "states.txt"), "w",
                      encoding="utf-8", newline="\n") as handle:
                handle.write("".join(line + "\n" for line in states_lines))
        code, last, _output = run_control_verify(case, label,
                                                 test_dir=directory,
                                                 states=2000,
                                                 candidate=candidate)
        if reason is None:
            if code != 0 or not last.startswith("PASS:"):
                return ["with %s, %s did not pass: %r" % (why, name, last)], \
                    last
        elif code == 0 or not last.endswith(reason):
            return ["with %s, %s did not fail %s: %r"
                    % (why, name, reason, last)], last
        results.append(last)
    return [], " / ".join(results)


def check_perturb_floor_control(accepted_cases):
    return run_planted_controls(accepted_cases, (
        ("counted_loop", "check-perturb-floor-control",
         perturb_cut_edits(uncapped=False), "perturb_truncated",
         "every ordinary perturbed state cut short"),))


def check_perturb_lines_budget_control(accepted_cases):
    return run_planted_controls(accepted_cases, (
        ("caller_counter_values_062186",
         "check-perturb-lines-budget-control-counter",
         perturb_cut_edits(uncapped=True), "counter_line_perturb_budget",
         "only the caller value lines cut short"),
        ("counted_loop", "check-perturb-lines-budget-control-writer",
         perturb_cut_edits(uncapped=True), "writer_line_perturb_budget",
         "only the writer lines cut short")))


def check_caller_loop_coverage_control(accepted_cases):
    errors, last = run_planted_controls(accepted_cases, (
        ("caller_counter_values_062186", "check-caller-loop-coverage-control",
         [("        && g_run[0].loop_count[loop] > COUNTER_CAP)",
           "        && g_run[0].loop_count[loop] > COUNTER_CAP * 0x100u)")],
         "caller_counter_loop_uncovered",
         "a loop counted above the cap only past 0xFF00 back edges"),))
    if errors:
        return errors, last
    more, more_last = run_planted_controls(accepted_cases, (
        ("caller_counter_values_062186", "check-writer-loop-control",
         [("          writer_entered_full[writer] |= entered;",
           "          writer_entered_full[writer] |= 0;")],
         "writer_line_unperturbed",
         "no complete writer replica taken as running through a counted "
         "loop"),), states_lines=["d7.w=0x0010"])
    return more, last + " / " + more_last


NEIGHBOUR_PIN_ALL = (
    "    if (!(pins->regs & (1ull << bit))) continue;\n",
    "    if (0 && !(pins->regs & (1ull << bit))) continue;\n")
WRITER_FORM_FIXED = (
    "ram_form_bases[splitmix64(token ^ 0x6A09E667ull) % 3u]",
    "ram_form_bases[(token >> 48) % 3u]")
EDGE_ROOTS_OFF = (
    "  return g_edge_root_count[edge][0] + writer;\n",
    "  return g_min_edge_roots;\n")


def check_neighbour_sample_control(cases):
    """The bit-12 copies are wrong only when bit 12 of a0 is clear and the
    form copy only when a0 is the 00E0 mirror; the writer's lines all hold
    the right a0. A focused state that keeps every register of its parent
    leaves the bit-12 copies to fail only coverage, and without the count
    of independent roots as well they pass; the form copy passes only when
    focused states keep the parent's registers and the writer's lines all
    take one form, and fails ram with either defence alone."""
    return run_planted_controls(cases, (
        ("neighbour-address-0188B8", "check-neighbour-pin-control",
         [NEIGHBOUR_PIN_ALL], "coverage",
         "focused states that keep every register of the parent"),
        ("neighbour-address-0156E6", "check-neighbour-pin-control-2",
         [NEIGHBOUR_PIN_ALL], "coverage",
         "focused states that keep every register of the parent"),
        ("neighbour-address-0156E6", "check-edge-roots-control",
         [NEIGHBOUR_PIN_ALL, EDGE_ROOTS_OFF], None,
         "focused states that keep every register and no count of "
         "independent roots"),
        ("neighbour-address-0188B8", "check-writer-focus-parent-control",
         [("    if (run_kind == KIND_DIRECTED && is_writer_token(token)\n",
           "    if (0 && run_kind == KIND_DIRECTED && is_writer_token(token)\n")],
         "coverage", "no writer line taken as a focus parent"),
        ("neighbour-form-0188B8", "check-neighbour-form-control",
         [NEIGHBOUR_PIN_ALL, WRITER_FORM_FIXED], None,
         "focused states that keep every register and writer lines of one "
         "address form"),
        ("neighbour-form-0188B8", "check-neighbour-form-control-pins",
         [NEIGHBOUR_PIN_ALL], "ram",
         "focused states that keep every register (writer forms drawn)"),
        ("neighbour-form-0188B8", "check-neighbour-form-control-writer",
         [WRITER_FORM_FIXED], "ram",
         "writer lines of one address form (focused states drawn)")))


def check_perturb_read_set_control(accepted_cases):
    return run_planted_controls(accepted_cases, (
        ("caller_counter_values_062186", "check-perturb-read-set-control",
         [("  if (g_read_count >= READ_LOG_CAP) {",
           "  if (g_read_count >= 1) {")],
         "counter_line_perturb_budget",
         "a perturbation set of one address"),))


def check_index_directed_control(accepted_cases):
    case = next((item for item in accepted_cases
                 if item["name"] == "jump_table_0C9CD0"), None)
    if case is None:
        return ["fixture jump_table_0C9CD0 is missing"], ""
    old = ("  for (long line = 0; line < INDEX_DIRECTED_STATE_COUNT; "
           "line++) {")
    new = ("  for (long line = 0; line < INDEX_DIRECTED_STATE_COUNT; "
           "line++) {\n    (void)line;\n    break;")
    directory = scratch_harness(
        os.path.join(WORK_ROOT, "check-index-directed-control"), [(old, new)])
    if directory is None:
        return ["harness.c does not hold the index directed state loop"], ""
    code, last, _output = run_control_verify(
        case, "check-index-directed-control", test_dir=directory)
    if code == 0 or not last.startswith("FAIL:") \
            or not last.endswith("coverage"):
        return ["with directed index states disabled the unmasked fixture "
                "did not fail coverage: %r" % last], last
    return [], last


def check_computed_membership_control():
    directory = os.path.join(WORK_ROOT, "check-computed-membership-control")
    candidate = os.path.join(directory, "candidate")
    os.makedirs(candidate, exist_ok=True)
    with open(os.path.join(candidate, "fn_035822.c"), "w",
              encoding="utf-8", newline="\n") as handle:
        handle.write(
            "#include \"m68k.h\"\n"
            "#include \"m68k_hand.h\"\n\n"
            "void hand_035822(struct cpu *c)\n"
            "{\n"
            "  SYNC(0x035822);\n"
            "  CHARGE(462);\n"
            "  m68k_jump_to(c, 0x004C3E, 0x035838);\n"
            "}\n")
    with open(os.path.join(candidate, "meta.txt"), "w",
              encoding="utf-8", newline="\n") as handle:
        handle.write("name=dispatch_object_state\nsync=\n")
    case = {"fn": 0x035822, "states": 400, "seed": 20480379,
            "directory": candidate}
    code, last, _output = run_control_verify(
        case, "check-computed-membership-control-pristine")
    expected = ("m68k_jump_to target 0x004C3E is not in the recovered "
                "target set of 0x035838")
    if code == 0 or expected not in last:
        return ["the membership lint did not refuse the literal target: %r"
                % last], last
    saved = globals()["computed_membership_problem"]
    try:
        globals()["computed_membership_problem"] = lambda *args: None
        code, absent_last, _output = run_control_verify(
            case, "check-computed-membership-control-absent")
    finally:
        globals()["computed_membership_problem"] = saved
    if absent_last == last or expected in absent_last:
        return ["with the membership check absent the refusal did not "
                "change: %r" % absent_last], absent_last
    return [], absent_last


CHECK_SELF_PARTS = (
    "game-flags", "hidden-seed", "names-identity", "readability-debt",
    "stub-control", "computed-exit-control", "computed-target-control",
    "jump-targets-control", "computed-membership-control",
    "index-directed-control", "divide-proof-control",
    "perturbed-lines-control", "perturb-floor-control",
    "perturb-lines-budget-control", "perturb-read-set-control",
    "caller-loop-coverage-control", "neighbour-sample-control",
    "hand-accept",
    "verifier-fixes-units")
CHECK_CASE_KINDS = (("accepted", "accepted"), ("mutants", "mutants"),
                    ("seed", "seed_fixtures"), ("open", "open"))


def unit_folds(code):
    path = os.path.join(ROOT, "unit_fold.c")
    expanded = '# 1 "%s"\n%s\n' % (path, code)
    return {record["value"] for record in folded_constants(expanded, path, ())}


def unit_division(code):
    return division_errors(lex_c(code, strict=False))


def unit_info(fn, rom):
    record = load_function(fn)
    if record is None:
        raise VerifyError("%06X is not in the analysis" % fn)
    return FunctionInfo(fn, record, rom)


def check_verifier_fixes_units():
    """Each static part of verifier-fixes-1 on a case it must accept and a
    neighbour it must still refuse."""
    problems = []
    seen = []

    def expect(name, condition, detail):
        seen.append(name)
        if not condition:
            problems.append("%s: %s" % (name, detail))

    call = unit_folds("void f(void) { unsigned x = rd8(0xFFEA3Au) & 0x0F; }")
    plain = unit_folds("void f(void) { unsigned x = (0xFFEA3Au) & 0x0F; }")
    expect("r11-call-result", 0xA not in call,
           "a call's result & 0x0F folded to %s" % sorted(call))
    expect("r11-plain-fold", 0xA in plain,
           "(0xFFEA3A) & 0x0F no longer folds: %s" % sorted(plain))
    product = unit_folds(
        "void f(unsigned ones) { unsigned x = 266 + 2 * ones * 7; }")
    expect("r11-precedence-product-right", 268 not in product,
           "266 + 2 * ones * 7 folded to %s" % sorted(product))
    sum_after = unit_folds(
        "void f(unsigned x) { unsigned y = x * 2 + 0x80; }")
    expect("r11-precedence-product-left", 0x82 not in sum_after,
           "x * 2 + 0x80 folded to %s" % sorted(sum_after))
    grouped = unit_folds(
        "void f(unsigned x) { unsigned y = x + 2 * 7 - (1 + 4) * x; }")
    expect("r11-precedence-grouped", {14, 5} <= grouped,
           "x + 2 * 7 - (1 + 4) * x folds to %s, not 0xE and 5"
           % sorted(grouped))
    for name, expression, value in (
            ("r11-fold-cast", "(uint32_t)0x80 * 0x7F", 0x3F80),
            ("r11-fold-cast-unsigned", "(unsigned)0x80 * 0x7F + x", 0x3F80),
            ("r11-fold-cast-truncates", "(uint8_t)(0x100 + 0xFF) + x", 0xFF),
            ("r11-fold-sum-run", "x + 0x7F + 0x80", 0xFF),
            ("r11-fold-difference-run", "x - 0x7F - 0x80", 0xFFFFFF01),
            ("r11-fold-product-run", "x * 0x80 * 0x7F", 0x3F80),
            ("r11-fold-or-run", "x | 0x80 | 0x7F00", 0x7F80),
            ("r11-fold-and-run", "x & 0xFF00 & 0x7FFF", 0x7F00),
            ("r11-fold-xor-run", "(x ^ 0x8000 ^ 0x7F) == 0", 0x807F),
            ("r11-fold-subscript-run", "p[1] + 0x7F + 0x80", 0xFF),
            ("r11-fold-sizeof-run", "sizeof(int) * 0x80 * 0x7F", 0x3F80),
            ("r11-fold-negated", "-0x80 * 0x7F", 0xFFFFC080),
            ("r11-fold-leading", "0x80 * 0x7F * x", 0x3F80),
            ("r11-fold-compared", "x == 0x7F + 0x80", 0xFF)):
        folds = unit_folds("void f(unsigned x, uint8_t *p) { unsigned y = "
                           "%s; }" % expression)
        expect(name, value in folds, "%s folds to %s, not 0x%X"
               % (expression, sorted(folds), value))
    kept = unit_folds("void f(void) { unsigned y = "
                      "(uint32_t)(int32_t)(int16_t)0xFFE650u; }")
    expect("r11-fold-cast-of-literal", not kept,
           "a cast of one literal (a names.h address in word form) folded to "
           "%s" % sorted(kept))
    path = os.path.join(ROOT, "unit_fold.c")
    narrowed = [(record["value"], record["wide"]) for record in
                folded_constants('# 1 "%s"\nvoid f(uint8_t s) { s &= '
                                 '(uint8_t)~(0x10 | 0x20); }\n' % path,
                                 path, ())]
    expect("r11-fold-cast-wide", narrowed == [(0xCF, 0xFFFFFFCF)],
           "(uint8_t)~(0x10 | 0x20) folded to %s, not 0xCF under the cast "
           "and 0xFFFFFFCF above it" % narrowed)
    apart = unit_folds("void f(unsigned x) { unsigned y = 2 * x * 7; }")
    expect("r11-fold-apart", 14 not in apart,
           "2 * x * 7 folded the 2 and the 7 that x separates: %s"
           % sorted(apart))
    rom = bytes(16)

    def flow_of(words):
        data = b"".join(word.to_bytes(2, "big") for word in words)
        return flow_groups(decode(data + rom, 0))

    groups, cond_regs, _flags, address_regs, _reads, _writes = flow_of(
        (0x1210,))
    expect("flow-move-byte", groups[0] == (flow_d(1, 1), 0, 0, 0,
                                           FLOW_ALL_EVENTS, 0)
           and address_regs == flow_a(0),
           "move.b (a0),d1 gives %r, address %X" % (groups, address_regs))
    groups, cond_regs, cond_flags, _address, _reads, _writes = flow_of(
        (0x51C8, 0xFFFE))
    expect("flow-dbcc-counter", cond_regs == flow_d(0, 2) and cond_flags == 0
           and groups == [(flow_d(0, 2), 0, flow_d(0, 2), 0, 0, 0)],
           "dbf d0 gives %r, condition %X/%X" % (groups, cond_regs,
                                                 cond_flags))
    groups, _cond, _flags, address_regs, _reads, _writes = flow_of(
        (0x1430, 0x1000))
    expect("flow-index-address", groups[0][2] == 0
           and address_regs == flow_a(0) | flow_d(1, 2),
           "move.b 0(a0,d1.w),d2 uses %X, address %X"
           % (groups[0][2], address_regs))
    groups, _cond, _flags, _address, _reads, _writes = flow_of((0xE368,))
    expect("flow-shift-count-keeps-x", groups[0][3] & FLOW_X
           and groups[0][2] == flow_d(0, 2) | flow_d(1, 1),
           "lsl.w d1,d0 gives %r: a zero count keeps X" % (groups,))
    guarded = unit_division(
        "void f(struct cpu *c) { uint16_t d = c->d[1]; if (d == 0) "
        "m68k_divide_by_zero(c, 0x1234); c->d[0] = c->d[0] / d; }")
    bare = unit_division(
        "void f(struct cpu *c) { uint16_t d = c->d[1]; "
        "c->d[0] = c->d[0] / d; }")
    expect("division-guarded", not guarded, "; ".join(guarded))
    expect("division-unguarded", bool(bare), "an unguarded / passed")
    rom = read_rom()
    try:
        facts = static_facts(unit_info(0x02AC70, rom))
        expect("infeasible-edge", (0x02AC8E, 0x02AC90) in facts["infeasible"],
               "02AC8E -> 02AC90 not proven infeasible: %s"
               % sorted(facts["infeasible"]))
        expect("infeasible-only-decided", len(facts["infeasible"]) == 1,
               "more edges than the decided bge: %s"
               % sorted(facts["infeasible"]))
        divides = {site: proof for site, _source, proof
                   in static_facts(unit_info(0x055CC6, rom))["divides"]}
        expect("divisor-unproven", divides.get(0x055D84, "x") is None,
               "055D84's divisor (a RAM word) was proven nonzero")
        expect("divisor-proven", divides.get(0x055D98) is not None,
               "055D98's divisor, nonzero after the divide at 055D84, was "
               "not proven")
        for fn, head, wanted in ((0x057404, 0x057432, {"one"}),
                                 (0x053614, 0x05361A, {"many"}),
                                 (0x0044B2, 0x0044C2, {"many"}),
                                 (0x0C8A98, 0x0C8A9E,
                                  {"zero", "one", "many"})):
            classes, why = verify_loops.loop_classes(unit_info(fn, rom), rom)
            got = set((classes or {}).get(head, ())) or why
            expect("loop-classes-%06X" % fn, got == wanted,
                   "loop %06X reaches %s, expected %s" % (head, got, wanted))
        classes, why = verify_loops.loop_classes(unit_info(0x012956, rom),
                                                 rom)
        expect("loop-classes-jmp-inside", classes is None
               and "01296C: jmp continues inside the function" in (why or ""),
               "012956's jmp at 01296C into 00631A gave %s / %s"
               % (classes, why))
        for fn, head in ((0x0049CC, 0x0049D8), (0x0073B6, 0x0073F4)):
            info = unit_info(fn, rom)
            classes, _why = verify_loops.loop_classes(info, rom)
            count, reason = prove_loop_counts(info).get(head, (0, ""))
            expect("shared-head-%06X" % fn,
                   head in verify_loops.shared_heads(info)
                   and head not in (classes or {}) and count is None
                   and "share the head" in reason,
                   "%06X's shared head %06X: classes %s, dbf %s (%s)"
                   % (fn, head, (classes or {}).get(head), count, reason))
        counters = caller_counters(unit_info(0x014F1E, rom))
        expect("counter-from-caller", set(counters) == {5},
               "014F1E's dbf d5 counters: %s" % counters)
        expect("counter-from-immediate",
               not caller_counters(unit_info(0x057404, rom)),
               "057404's moveq #1 counter was taken as the caller's")
        caller = FunctionInfo(0x004FCA, load_function(0x004FCA), rom)
        _found, why = values_before(caller, 0x005010, 6)
        expect("caller-walk-call", any("meets the call at 005010" in item
                                       for item in why),
               "004FCA's d6 at the jsr 005050 inside its loop: %s" % why)
        _values, reasons = counter_values(
            unit_info(0x005416, rom), {7: ()}).get(7, ([], []))
        expect("caller-outside-analysis", any("at 00BDAA" in item
                                              for item in reasons),
               "005416's jsr at 00BDA8 outside the analysis: %s" % reasons)
        known = analysed_instructions()
        spare = next(offset for offset in range(0x062186 - 0x200, 0, -2)
                     if not any(offset + step - back in known
                                for step in range(0, 6, 2)
                                for back in range(0, 10, 2)))
        target = spare + 0x40
        disp = target - (spare + 2)
        for form, planted in (("bsr.w", (0x6100, disp)),
                              ("bsr.s", (0x6100 | disp,)),
                              ("beq.w", (0x6700, disp)),
                              ("dbf", (0x51C9, disp)),
                              ("jsr-pc", (0x4EBA, disp)),
                              ("lea-pc", (0x43FA, disp)),
                              ("table", (target >> 16, target & 0xFFFF))):
            patched = bytearray(rom)
            for index, word in enumerate(planted):
                patched[spare + 2 * index:spare + 2 * index + 2] = (
                    word.to_bytes(2, "big"))
            found = unanalysed_references(target, bytes(patched))
            expect("caller-reference-%s" % form,
                   any(offset == spare for offset, _form in found),
                   "a %s to %06X planted at %06X outside the analysis was "
                   "not found: %s" % (form, target, spare, found))
        for fn, register, wanted, unknown in ((0x062186, 7, [0x57F, 0xAFF],
                                               False),
                                              (0x014F22, 5, [], True)):
            info = unit_info(fn, rom)
            values, reasons = counter_values(
                info, caller_counters(info)).get(register, ([], []))
            expect("caller-values-%06X" % fn,
                   values == wanted and bool(reasons) == unknown,
                   "%06X's d%d caller values %s, unknown %s"
                   % (fn, register, values, reasons))
    except VerifyError as error:
        problems.append(str(error))
    return problems, "%d checks (%s)" % (len(seen), ",".join(seen))


def check_parts():
    """(kind, name) of every independent part of check(), in its order."""
    parts = [("self", name) for name in CHECK_SELF_PARTS]
    for kind, directory in CHECK_CASE_KINDS:
        parts += [(kind, os.path.basename(path))
                  for path in case_directories(directory)]
    return parts


def check_hand_accept_self_test():
    result = subprocess.run(
        [sys.executable, os.path.join(ROOT, "tools", "hand_accept.py"),
         "self-test"], cwd=ROOT, capture_output=True, text=True)
    lines = (result.stdout + result.stderr).strip().splitlines()
    last = lines[-1] if lines else ""
    if result.returncode == 0 and last.startswith("PASS:"):
        return [], last
    return ["hand_accept.py self-test exit %d: %s"
            % (result.returncode, last)], last


def check(args):
    if args.list:
        for kind, name in check_parts():
            print(kind, name)
        return 0
    only = {name for name in args.only.split(",") if name}
    failures = []
    accepted_cases = [read_case(path) for path in case_directories("accepted")]
    mutant_cases = [read_case(path) for path in case_directories("mutants")]
    open_cases = [read_case(path) for path in case_directories("open")]
    seed_root = os.path.join(TEST_DIR, "seed_fixtures")
    seed_cases = ([read_case(path) for path in
                   sorted(os.path.join(seed_root, name)
                          for name in os.listdir(seed_root)
                          if os.path.isdir(os.path.join(seed_root, name)))]
                  if os.path.isdir(seed_root) else [])
    for case in mutant_cases:
        if not case["expect"]:
            raise VerifyError("mutant %s has no expect= line" % case["name"])
    for case in open_cases:
        if not case.get("open"):
            raise VerifyError("open attack %s has no open= line" % case["name"])
    for case in accepted_cases + mutant_cases:
        if case.get("live_flag") or case.get("dead_flag"):
            check_table_flags(case)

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

    if not only or "stub-control" in only:
        problems, control_last = check_stub_control(accepted_cases)
        if problems:
            failures.append("stub-control")
            print("not ok stub-control: %s" % "; ".join(problems))
        else:
            print("ok stub-control: a stub that returns instead of ending "
                  "the run fails the check: %s" % control_last)

    controls = (
        ("computed-exit-control",
         lambda: check_computed_exit_control(accepted_cases),
         "computed exit recognition absent makes the jump-table fixture fail "
         "as invalid"),
        ("computed-target-control",
         lambda: check_computed_target_control(mutant_cases),
         "exit target comparison absent makes the wrong-index mutant pass"),
        ("jump-targets-control",
         lambda: check_jump_targets_control(accepted_cases),
         "jump target coverage check absent lets a partial run pass"),
        ("computed-membership-control",
         check_computed_membership_control,
         "recovered-target membership lint absent changes the refusal"),
        ("index-directed-control",
         lambda: check_index_directed_control(accepted_cases),
         "directed index states disabled makes the unmasked jump-table "
         "fixture fail coverage"),
        ("perturbed-lines-control",
         lambda: check_perturbed_lines_control(accepted_cases),
         "without the perturbed pass a caller value line fails, and "
         "without the replicas' alternation a writer line fails"),
        ("perturb-floor-control",
         lambda: check_perturb_floor_control(accepted_cases),
         "every ordinary perturbed state cut short makes the sync-point "
         "loop fixture fail perturb_truncated"),
        ("perturb-lines-budget-control",
         lambda: check_perturb_lines_budget_control(accepted_cases),
         "only the uncapped lines cut short makes the caller value fixture "
         "fail counter_line_perturb_budget and the writer fixture "
         "writer_line_perturb_budget"),
        ("caller-loop-coverage-control",
         lambda: check_caller_loop_coverage_control(accepted_cases),
         "a dbf loop of a caller counter never counted above the cap makes "
         "the caller value fixture fail caller_counter_loop_uncovered, and "
         "a writer line whose complete replicas skip the counted loop fails "
         "writer_line_unperturbed"),
        ("neighbour-sample-control",
         lambda: check_neighbour_sample_control(accepted_cases
                                                + mutant_cases),
         "focused states that keep every register of their parent let the "
         "two bit-12 mutants fail only coverage, without the independent-"
         "root count as well they pass, without writer parents the 0188B8 "
         "mutant fails coverage, and the 00E0-form mutant passes only when "
         "focused states keep the registers and writer lines share one "
         "form"),
        ("perturb-read-set-control",
         lambda: check_perturb_read_set_control(accepted_cases),
         "a read set past the perturbation set makes the caller value "
         "fixture fail counter_line_perturb_budget"),
        ("divide-proof-control",
         lambda: check_divide_proof_control(accepted_cases),
         "a divisor wrongly taken as proven nonzero makes the zero-divisor "
         "states of the divide fixture fail proof_contradicted"),
        ("verifier-fixes-units", check_verifier_fixes_units,
         "R11 call results, the division lint, infeasible edges, nonzero "
         "divisors, loop classes and caller counters accept their case and "
         "refuse the neighbour"),
        ("hand-accept", check_hand_accept_self_test,
         "a LIVE=1 install is refused while a live condition is unmet, a "
         "staged or shipped file changed after verification is refused, and "
         "single and batch acceptance run the acceptance state count"),
    )
    for control_name, control, description in controls:
        if only and control_name not in only:
            continue
        try:
            problems, control_last = control()
        except Exception as error:
            problems, control_last = ["control raised %s" % error], ""
        if problems:
            failures.append(control_name)
            print("not ok %s: %s" % (control_name, "; ".join(problems)))
        else:
            print("ok %s: %s: %s" % (control_name, description,
                                     control_last))

    accepted = 0
    readability_debt = 0
    for case in accepted_cases:
        if only and case["name"] not in only:
            continue
        label = "check-accepted-" + case["name"]
        code, last, output = run_verifier_subprocess(case, label)
        if case.get("readability"):
            problem = readability_outcome(case, label, code, last, output)
            if problem is None:
                readability_debt += 1
                print("ok readability-debt %s %06X (%s): both builds agree; "
                      "readability errors %s as expected (a shape written "
                      "before the rules): %s"
                      % (case["name"], case["fn"], case.get("shape", "-"),
                         case["readability"], last))
            else:
                failures.append(case["name"])
                print("not ok accepted %s %06X: %s: %s"
                      % (case["name"], case["fn"], problem, last))
                print(output[-4000:])
        elif case.get("omits") and omitted_flags_verdict(case) is not None:
            pattern = omitted_flags_verdict(case)
            if code != 0 and re.search(pattern, last):
                accepted += 1
                print("ok accepted %s %06X (%s): the table makes an omitted "
                      "flag live, and the verifier reports it (%s): %s"
                      % (case["name"], case["fn"], case.get("shape", "-"),
                         pattern, last))
            else:
                failures.append(case["name"])
                print("not ok accepted %s %06X: the table makes an omitted "
                      "flag live, expected %s: %s"
                      % (case["name"], case["fn"], pattern, last))
                print(output[-4000:])
        elif code == 0 and last.startswith("PASS:"):
            exit_problem = (exit_states_outcome(case, label, last)
                            if case.get("shows_exit_states") else None)
            if exit_problem is None and case.get("shows_jump_targets"):
                exit_problem = jump_targets_outcome(case, label, last)
            if exit_problem is not None:
                failures.append(case["name"])
                print("not ok accepted %s %06X: %s: %s"
                      % (case["name"], case["fn"], exit_problem, last))
                print(output[-4000:])
                continue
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
            skipped_problem = None
            skipped_last = ""
            if case.get("lint_skipped"):
                import contextlib
                import io
                buffer = io.StringIO()
                try:
                    with contextlib.redirect_stdout(buffer):
                        skipped_code = verify_comparison_only(
                            case["fn"], case["directory"],
                            states=case["states"], seed=case["seed"],
                            label="check-mutant-lint-skipped-"
                            + case["name"])
                except VerifyError as error:
                    skipped_last = "FAIL: verify-leaf FN=%06X seed=%d %s" % (
                        case["fn"], case["seed"], error)
                    skipped_code = 1
                else:
                    skipped_lines = [line for line in buffer.getvalue()
                                     .splitlines()
                                     if line.startswith(("PASS:", "FAIL:"))]
                    skipped_last = skipped_lines[-1] if skipped_lines else ""
                    skipped_code = 0 if skipped_last.startswith("PASS:") else 1
                if not (skipped_code != 0
                        and skipped_last.startswith("FAIL: verify-leaf")
                        and re.search(case["lint_skipped"], skipped_last)
                        and "lint:" not in skipped_last
                        and not skipped_last.endswith(" readability")):
                    skipped_problem = ("lint-skipped run gave %r, expected %s"
                                       % (skipped_last,
                                          case["lint_skipped"]))
            if skipped_problem is not None:
                failures.append(case["name"] + "-lint-skipped")
                print("not ok rejected %s lint-skipped: %s"
                      % (case["name"], skipped_problem))
                print(output[-4000:])
            else:
                rejected += 1
                print("ok rejected %s: %s" % (case["name"], last[:240]))
        else:
            failures.append(case["name"])
            print("not ok rejected %s (code %d, expected one of %s): %s"
                  % (case["name"], code, case["expect"], last))
            print(output[-4000:])

    seed_found = 0
    seed_lint_refused = 0
    open_seed = []
    for case in seed_cases:
        if only and case["name"] not in only:
            continue
        label = "check-seed-lint-" + case["name"]
        code, last, output = run_verifier_subprocess(case, label)
        r11 = re.search(r"^readability: R11 error:", output, re.M) is not None
        if code != 0 and last.startswith("FAIL:") and \
                last.endswith(" readability") and r11:
            seed_lint_refused += 1
        else:
            failures.append("seed-lint-" + case["name"])
            print("not ok seed fixture %s normal run did not refuse R11: %s"
                  % (case["name"], last))
            print(output[-4000:])
        import contextlib
        import io
        buffer = io.StringIO()
        try:
            with contextlib.redirect_stdout(buffer):
                verify_comparison_only(case["fn"], case["directory"],
                                       states=DEFAULT_STATES,
                                       seed=case["seed"],
                                       label="check-seed-compare-"
                                       + case["name"])
        except VerifyError as error:
            comparison_last = "FAIL: verify-leaf FN=%06X seed=%d %s" % (
                case["fn"], case["seed"], error)
            comparison_code = 1
        else:
            lines = [line for line in buffer.getvalue().splitlines()
                     if line.startswith(("PASS:", "FAIL:"))]
            comparison_last = lines[-1] if lines else ""
            comparison_code = 0 if comparison_last.startswith("PASS:") else 1
        found = (comparison_code != 0
                 and comparison_last.startswith("FAIL: verify-leaf")
                 and not comparison_last.endswith(" readability")
                 and "lint:" not in comparison_last)
        if found:
            seed_found += 1
            print("ok seed fixture %s: lint R11 refused; comparison alone "
                  "found it: %s" % (case["name"], comparison_last))
        else:
            open_seed.append(case["name"])
            print("open seed fixture %s: lint R11 refused=%s; comparison "
                  "alone did not find it: %s"
                  % (case["name"], seed_lint_refused > 0, comparison_last))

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
    open_attacks = still_open + len(open_seed)
    open_seed_text = ",".join(open_seed) or "-"
    if failures:
        print("FAIL: check-verify-leaf accepted=%d/%d "
              "(equal on sampled states, not proven equal) "
              "readability_debt=%d mutants_rejected=%d/%d "
              "open_attacks=%d seed_fixtures_found=%d/%d open_seed=%s "
              "failing=%s"
              % (accepted, ran_accepted, readability_debt, rejected,
                 ran_mutants, open_attacks, seed_found, len(seed_cases),
                 open_seed_text, ",".join(failures)))
        return 1
    print("PASS: check-verify-leaf accepted=%d (equal on sampled states, "
          "not proven equal) readability_debt=%d mutants_rejected=%d/%d "
          "open_attacks=%d seed_fixtures_found=%d/%d open_seed=%s"
          % (accepted, readability_debt, rejected, ran_mutants, open_attacks,
             seed_found, len(seed_cases), open_seed_text))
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
    verify_parser.add_argument("--live", action="store_true")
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

    coverage_parser = sub.add_parser("jump-coverage")
    coverage_parser.add_argument("--fn", action="append")
    coverage_parser.add_argument("--all-recovered", action="store_true")
    coverage_parser.add_argument("--states", type=int, default=DEFAULT_STATES)
    coverage_parser.add_argument("--seed", type=lambda value: int(value, 0))
    coverage_parser.add_argument("--label", default="jump-coverage")
    coverage_parser.add_argument("--shard")
    coverage_parser.add_argument("--wait-machine", action="store_true")

    lumps_parser = sub.add_parser("lumps")
    lumps_parser.add_argument("--fn", required=True)
    lumps_parser.add_argument("--sync", default="")
    lumps_parser.add_argument("--label", default="lumps")

    check_parser = sub.add_parser("check")
    check_parser.add_argument("--only", default="")
    check_parser.add_argument("--list", action="store_true")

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
        if args.command == "jump-coverage":
            jump_coverage(args)
            return 0
        if args.command == "check":
            return check(args)
    except VerifyError as error:
        if args.command == "verify":
            print("FAIL: verify-leaf FN=%s %s"
                  % (str(args.fn).upper(), error))
        elif args.command == "lumps":
            print("FAIL: verify-leaf-lumps FN=%s %s"
                  % (str(args.fn).upper(), error))
        elif args.command == "jump-coverage":
            print("FAIL: verify-leaf-jump-coverage %s" % error)
        else:
            print("FAIL: verify-leaf %s" % error)
        return 1
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
