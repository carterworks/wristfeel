"""Whole-program translation: one 68000 function becomes one C function.

`Program` owns the decisions that the per-instruction emitters must not make:
which branch targets are labels of the same function, which are entries of
other translated functions (tail calls) and which are addresses outside the
translated image (dispatched through `m68k_jump`).  `ProgramFlow` is the `Flow`
the emitters see while a game function is translated.
"""

from collections import Counter

from .cycles import base_cost
from .decode import format_insn
from .emit import Flow, Unsupported, emit_insn, supported

HARDWARE_START = 0xA00000
HARDWARE_END = 0xDFFFFF

SR_WRITE_OPS = frozenset({
    "move_to_sr", "ori_sr", "andi_sr", "eori_sr", "rte",
})
SHIFT_OPS = frozenset({
    "asl", "asr", "lsl", "lsr", "rol", "ror", "roxl", "roxr",
})
REGISTER_INDIRECT_MODES = frozenset({
    "ind", "postinc", "predec", "disp", "index",
})
NO_EA_ACCESS_OPS = frozenset({"lea", "jmp", "jsr", "pea"})


def mask(addr):
    return addr & 0xFFFFFF


def _muls_max_extra_cycles():
    """Largest `2 * popcount(x ^ (x << 1))` the MULS emitter can produce."""
    best = 0
    for raw in range(0x10000):
        signed = raw - 0x10000 if raw & 0x8000 else raw
        value = signed & 0xFFFFFFFF
        transitions = (value ^ ((value << 1) & 0xFFFFFFFF)) & 0xFFFFFFFF
        cycles = bin(transitions).count("1") - (1 if signed > 0 else 0)
        if cycles > best:
            best = cycles
    return 2 * best


MULS_MAX_EXTRA_CYCLES = _muls_max_extra_cycles()


def extra_max_cycles(insn):
    """Upper bound of the generated data-dependent extra, in CPU cycles.

    None means this tool has no rule for the extra of that op; the sync-list
    check then refuses to bound a lump through it.
    """
    if insn.op == "bcc":
        return 0 if insn.length == 2 else 2
    if insn.op == "dbcc":
        return 2
    if insn.op == "scc":
        if insn.dst is not None and insn.dst.mode == "dreg" and insn.cond != 0:
            return 2
        return 0
    if insn.op == "movem":
        return len(insn.extra["regs"]) * (8 if insn.size == 4 else 4)
    if insn.op in SHIFT_OPS:
        if insn.src is None:
            return 0
        if insn.src.mode == "imm":
            return 2 * insn.src.value
        return 2 * 63
    if insn.op == "mulu":
        return 32
    if insn.op == "muls":
        return MULS_MAX_EXTRA_CYCLES
    return None


def hardware_access(insn):
    """'yes', 'no' or 'unknown' for a static hardware address operand.

    'yes' is an absolute operand inside 0xA00000-0xDFFFFF.  'unknown' is a
    register-indirect operand, whose run-time address this tool cannot know.
    """
    if insn.op in NO_EA_ACCESS_OPS:
        return "no"
    result = "no"
    for operand in (insn.src, insn.dst):
        if operand is None:
            continue
        if operand.mode in ("absw", "absl"):
            if HARDWARE_START <= mask(operand.value) <= HARDWARE_END:
                return "yes"
        elif operand.mode in REGISTER_INDIRECT_MODES:
            result = "unknown"
    return result


def hardware_address(insn):
    if insn.op in NO_EA_ACCESS_OPS:
        return None
    for operand in (insn.src, insn.dst):
        if operand is None or operand.mode not in ("absw", "absl"):
            continue
        value = mask(operand.value)
        if HARDWARE_START <= value <= HARDWARE_END:
            return value
    return None


def writes_sr(insn):
    return insn.op in SR_WRITE_OPS


def _u32(value):
    return "0x%08Xu" % (value & 0xFFFFFFFF)


def _c_string(text):
    return text.replace("\\", "\\\\").replace('"', '\\"')


class ProgramStats:
    def __init__(self):
        self.instructions = 0
        self.untranslated = Counter()
        self.tail_calls = 0
        self.jump_calls = 0


class ProgramFlow(Flow):
    def __init__(self, function, functions, external_wrappers, stats, logical_pc):
        self.function = function
        self.functions = functions
        self.external_wrappers = external_wrappers
        self.stats = stats
        self.logical_pc = logical_pc
        ordered = list(function.insns)
        self.insns = set(ordered)
        self.following = {
            addr: ordered[index + 1] for index, addr in enumerate(ordered[:-1])
        }

    def pc_relative(self, value):
        return self.logical_pc(value)

    def after_sr_write(self, ctx, next_pc):
        if isinstance(next_pc, int):
            next_pc = _u32(self.logical_pc(next_pc))
        ctx.emit(f"if (c->irq > c->imask && m68k_irq_in_insn(c, {next_pc})) return;")

    def _jump(self, ctx, target):
        target = mask(target)
        if target in self.insns:
            ctx.emit("goto L_%06X;" % target)
        elif target in self.functions or target in self.external_wrappers:
            self.stats.tail_calls += 1
            ctx.emit("__attribute__((musttail)) return fn_%06X(c);" % target)
        else:
            ctx.emit("c->pc = %s;" % _u32(target))
            ctx.emit("c->jump_from = 0x%06Xu;" % ctx.insn.addr)
            ctx.emit("c->jump_kind = 'j';")
            ctx.emit("__attribute__((musttail)) return m68k_jump(c);")

    def goto(self, ctx, target):
        target = mask(target)
        if target == self.following.get(ctx.insn.addr):
            return
        self._jump(ctx, target)

    def branch_if(self, ctx, cond_c_expr, target):
        target = mask(target)
        next_addr = ctx.insn.addr + ctx.insn.length
        if target == self.following.get(ctx.insn.addr) == next_addr:
            return
        if target in self.insns:
            ctx.emit("if (%s) goto L_%06X;" % (cond_c_expr, target))
        elif target in self.functions or target in self.external_wrappers:
            self.stats.tail_calls += 1
            ctx.emit("if (%s) {" % cond_c_expr)
            ctx.emit("  __attribute__((musttail)) return fn_%06X(c);" % target)
            ctx.emit("}")
        else:
            ctx.emit("if (%s) {" % cond_c_expr)
            ctx.emit("  c->pc = %s;" % _u32(target))
            ctx.emit("  c->jump_from = 0x%06Xu;" % ctx.insn.addr)
            ctx.emit("  c->jump_kind = 'j';")
            ctx.emit("  __attribute__((musttail)) return m68k_jump(c);")
            ctx.emit("}")

    def _push_return(self, ctx, return_addr):
        ctx.emit("c->a[7] -= 4;")
        ctx.emit("wr32(c->a[7], %s);" % _u32(self.logical_pc(return_addr)))
        ctx.emit("return_slot = c->a[7];")

    def _resume(self, ctx, return_addr):
        ctx.emit("#ifdef M68K_TRACE")
        ctx.emit(
            "if ((c->pc & 0xFFFFFFu) != %s) m68k_stack_abandon(c, return_slot);"
            % _u32(mask(return_addr))
        )
        ctx.emit("#endif")
        ctx.emit(
            "while ((c->pc & 0xFFFFFFu) != %s) { "
            "if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return; }"
            % _u32(mask(return_addr))
        )

    def call(self, ctx, target, return_addr):
        target = mask(target)
        self._push_return(ctx, return_addr)
        if target in self.functions or target in self.external_wrappers:
            ctx.emit("fn_%06X(c);" % target)
        else:
            self.stats.jump_calls += 1
            ctx.emit("c->pc = %s;" % _u32(target))
            ctx.emit("c->jump_from = 0x%06Xu;" % ctx.insn.addr)
            ctx.emit("c->jump_kind = 'c';")
            ctx.emit("m68k_jump(c);")
        self._resume(ctx, return_addr)
        self.goto(ctx, return_addr)

    def call_indirect(self, ctx, addr_c_expr, return_addr):
        local = ctx.new("target")
        ctx.emit("uint32_t %s = %s;" % (local, addr_c_expr))
        self._push_return(ctx, return_addr)
        self.stats.jump_calls += 1
        ctx.emit("c->pc = (%s) & 0xFFFFFFu;" % local)
        ctx.emit("c->jump_from = 0x%06Xu;" % ctx.insn.addr)
        ctx.emit("c->jump_kind = 'c';")
        ctx.emit("m68k_jump(c);")
        self._resume(ctx, return_addr)
        self.goto(ctx, return_addr)

    def jump_indirect(self, ctx, addr_c_expr):
        ctx.emit("c->pc = (%s) & 0xFFFFFFu;" % addr_c_expr)
        ctx.emit("c->jump_from = 0x%06Xu;" % ctx.insn.addr)
        ctx.emit("c->jump_kind = 'j';")
        ctx.emit("__attribute__((musttail)) return m68k_jump(c);")

    def ret(self, ctx, addr_c_expr):
        ctx.emit("c->pc = (%s);" % addr_c_expr)
        ctx.emit("return;")

    def trap(self, ctx, reason):
        ctx.emit(
            'm68k_trap(c, 0x%06Xu, "%s");'
            % (ctx.insn.addr, _c_string(reason))
        )

    def fallthrough(self, ctx):
        target = mask(ctx.insn.addr + ctx.insn.length)
        if target == self.following.get(ctx.insn.addr):
            return
        self._jump(ctx, target)


TERMINAL_PREFIXES = (
    "goto ",
    "return;",
    "__attribute__((musttail)) return",
    "m68k_trap(",
)


class Program:
    def __init__(self, analysis, replacements=None, pc_highs=None):
        self.analysis = analysis
        self.image = analysis.image
        self.functions = analysis.functions
        self.pc_highs = dict(pc_highs or {})
        self.replacements = {}
        for addr, item in (replacements or {}).items():
            self.replacements[mask(addr)] = getattr(item, "symbol", item)
        self.external_wrappers = {
            addr for addr in self.replacements if addr not in self.functions
        }
        self.costs = {}
        self.stats = ProgramStats()

    def pc_high_of(self, addr):
        segment = self.image.segment_of(addr)
        if segment is None or segment.base == 0:
            return 0
        return self.pc_highs.get(segment.base, 0)

    def logical_pc(self, addr):
        return (addr & 0xFFFFFF) | (self.pc_high_of(addr) << 24)

    def name_of(self, entry):
        return "orig_%06X" % entry if entry in self.replacements else "fn_%06X" % entry

    def entries(self):
        return sorted(set(self.functions) | self.external_wrappers)

    def segments_of(self, function):
        found = []
        for addr in function.insns:
            segment = self.image.segment_of(addr)
            if segment is None or segment.base == 0:
                continue
            if segment not in found:
                found.append(segment)
        return found

    def segment_array_name(self, segment):
        return "seg_%06X_expected" % segment.base

    def _segment_guard(self, function, segment):
        text = 'RAM code differs from the translated segment %s' % segment.name
        return (
            "  if (memcmp(&ram[(0x%06X) & 0xFFFF], %s, %du) != 0) "
            "m68k_trap(c, 0x%06Xu, \"%s\");"
            % (
                segment.base,
                self.segment_array_name(segment),
                len(segment),
                function.entry,
                _c_string(text),
            )
        )

    def _instruction_block(self, function, insn):
        address = insn.addr
        prefix = "  L_%06X: INSN(0x%08X, %d)" % (
            address,
            self.logical_pc(address),
            base_cost(insn) * 7,
        )
        self.stats.instructions += 1
        if supported(insn):
            flow = ProgramFlow(
                function, self.functions, self.external_wrappers, self.stats,
                self.logical_pc,
            )
            try:
                lines = emit_insn(insn, flow)
            except Unsupported:
                lines = None
        else:
            lines = None
        if lines is None:
            self.stats.untranslated[insn.op] += 1
            reason = _c_string("untranslated: " + format_insn(insn))
            lines = [
                "{",
                '  m68k_trap(c, 0x%06Xu, "%s");' % (address, reason),
                "}",
            ]
        lines[0] = prefix + " " + lines[0]
        emitted_extra = any("c->pending += " in line for line in lines)
        bound = extra_max_cycles(insn) if emitted_extra else 0
        self.costs[address] = (
            base_cost(insn) * 7,
            emitted_extra,
            None if bound is None else bound * 7,
        )
        result = ["  " + line for line in lines]
        return result

    def _require_continuation(self, insn, next_addr, block):
        flow = insn.flow
        if flow in ("next", "call", "callind", "cond"):
            expected = mask(insn.addr + insn.length)
        elif flow == "jump":
            expected = mask(insn.target)
        else:
            expected = None
        if next_addr == expected:
            return
        last = block[-2].strip() if len(block) >= 2 else ""
        if last.startswith(TERMINAL_PREFIXES):
            return
        raise RuntimeError(
            "instruction %06X ends with %r and falls through to %s instead of %s"
            % (
                insn.addr,
                last,
                "%06X" % next_addr if next_addr is not None else "the end",
                "%06X" % expected if expected is not None else "a transfer",
            )
        )

    def function_body(self, function):
        body_name = self.name_of(function.entry)
        insns = list(function.insns.values())
        last = insns[-1]
        lines = [
            "/* %06X-%06X */" % (function.entry, mask(last.addr + last.length)),
            "void %s(struct cpu *c)" % body_name,
            "{",
        ]
        if any(insn.flow in ("call", "callind") for insn in insns):
            lines.append("  uint32_t return_slot;")
        for segment in self.segments_of(function):
            lines.append(self._segment_guard(function, segment))
        if insns and insns[0].addr != function.entry:
            lines.append("  goto L_%06X;" % function.entry)
        for index, insn in enumerate(insns):
            block = self._instruction_block(function, insn)
            next_addr = insns[index + 1].addr if index + 1 < len(insns) else None
            self._require_continuation(insn, next_addr, block)
            lines.extend(block)
        lines.append("}")
        lines.append("")
        return lines

    def game_wrapper_code(self, entry):
        symbol = self.replacements.get(entry)
        if symbol is None:
            return []
        return [
            "void fn_%06X(struct cpu *c) "
            "{ __attribute__((musttail)) return %s(c); }" % (entry, symbol),
            "",
        ]

    def record_wrapper_code(self, entry):
        address = mask(entry)
        return [
            "void fn_%06X(struct cpu *c)" % entry,
            "{",
            "  m68k_record_enter(0x%06Xu, c);" % address,
            "  orig_%06X(c);" % entry,
            "  m68k_record_leave(0x%06Xu, c);" % address,
            "}",
            "",
        ]

    def external_wrapper_code(self, entry, symbol):
        return [
            "/* %06X */" % entry,
            "void fn_%06X(struct cpu *c) "
            "{ __attribute__((musttail)) return %s(c); }" % (entry, symbol),
            "",
        ]

    def prototypes(self, record_all=False):
        lines = []
        declared = set()
        for entry in sorted(self.replacements):
            symbol = self.replacements[entry]
            if symbol in declared:
                continue
            declared.add(symbol)
            lines.append("extern void %s(struct cpu *c);" % symbol)
        if declared:
            lines.append("")
        for entry in self.entries():
            function = self.functions.get(entry)
            if function is None:
                lines.append("void fn_%06X(struct cpu *c);" % entry)
                continue
            if record_all or entry in self.replacements:
                lines.append("void orig_%06X(struct cpu *c);" % entry)
            lines.append("void fn_%06X(struct cpu *c);" % entry)
        return lines

    def function_graph(self, function):
        """Instructions, intra-function edges, calls and exits of one body."""
        insns = function.insns
        edges = {}
        calls = []
        exits = []
        for addr, insn in insns.items():
            next_addr = addr + insn.length
            succ = []
            flow = insn.flow
            if flow == "next":
                if next_addr in insns:
                    succ.append(("fall", next_addr))
                elif next_addr in self.functions or next_addr in self.external_wrappers:
                    exits.append(
                        {"site": addr, "kind": "tail", "target": mask(next_addr)}
                    )
                else:
                    exits.append(
                        {"site": addr, "kind": "jump", "target": mask(next_addr)}
                    )
            elif flow == "cond":
                if next_addr in insns:
                    succ.append(("fall", next_addr))
                elif next_addr in self.functions or next_addr in self.external_wrappers:
                    exits.append(
                        {"site": addr, "kind": "tail", "target": mask(next_addr)}
                    )
                else:
                    exits.append(
                        {"site": addr, "kind": "jump", "target": mask(next_addr)}
                    )
                target = mask(insn.target)
                if target in insns:
                    succ.append(
                        ("branch" if target > addr else "loop-back", target)
                    )
                elif target in self.functions or target in self.external_wrappers:
                    exits.append({"site": addr, "kind": "tail", "target": target})
                else:
                    exits.append({"site": addr, "kind": "jump", "target": target})
            elif flow == "jump":
                target = mask(insn.target)
                if target in insns:
                    succ.append(
                        ("branch" if target > addr else "loop-back", target)
                    )
                elif target in self.functions or target in self.external_wrappers:
                    exits.append({"site": addr, "kind": "tail", "target": target})
                else:
                    exits.append({"site": addr, "kind": "jump", "target": target})
            elif flow in ("call", "callind"):
                calls.append({
                    "site": addr,
                    "target": (
                        mask(insn.target) if flow == "call" else "indirect"
                    ),
                    "return": mask(next_addr),
                })
                if next_addr in insns:
                    succ.append(("fall", next_addr))
                else:
                    exits.append(
                        {"site": addr, "kind": "tail", "target": mask(next_addr)}
                    )
            elif flow in ("ret", "rte"):
                exits.append({"site": addr, "kind": insn.op})
            elif flow in ("trap", "illegal"):
                exits.append({"site": addr, "kind": "trap"})
            elif flow == "stop":
                exits.append({"site": addr, "kind": "stop"})
            elif flow == "jumpind":
                exits.append({"site": addr, "kind": "jump"})
            edges[addr] = succ
        return {"edges": edges, "calls": calls, "exits": exits}

    def _owners(self):
        owners = {}
        for entry, function in self.functions.items():
            for addr in function.insns:
                owners.setdefault(addr, []).append(entry)
        return owners

    def metadata_item(self, entry, owners=None):
        if owners is None:
            owners = self._owners()
        function = self.functions[entry]
        graph = self.function_graph(function)
        shared = set()
        for addr in function.insns:
            shared.update(item for item in owners[addr] if item != entry)
        instructions = []
        function_hardware = "no"
        function_writes_sr = False
        for addr, insn in function.insns.items():
            cost, has_extra, max_extra = self.costs.get(
                addr, (base_cost(insn) * 7, False, 0)
            )
            hardware = hardware_access(insn)
            sr = writes_sr(insn)
            if hardware == "yes" or (
                hardware == "unknown" and function_hardware == "no"
            ):
                function_hardware = hardware
            function_writes_sr = function_writes_sr or sr
            instructions.append({
                "address": addr,
                "cost": cost,
                "extra": has_extra,
                "max_extra": max_extra,
                "hardware": hardware,
                "writes_sr": sr,
            })
        last = list(function.insns.values())[-1]
        segment = self.image.segment_of(entry)
        return {
            "address": entry,
            "end": mask(last.addr + last.length),
            "bytes": sum(function.insn_lengths.values()),
            "instructions": instructions,
            "edges": [
                {"from": addr, "to": target, "kind": kind}
                for addr in sorted(graph["edges"])
                for kind, target in graph["edges"][addr]
            ],
            "calls": graph["calls"],
            "exits": graph["exits"],
            "hardware": function_hardware,
            "writes_sr": function_writes_sr,
            "shared": len(shared),
            "ram": segment is not None and segment.base != 0,
        }

    def metadata(self):
        owners = self._owners()
        return {
            "functions": [
                self.metadata_item(entry, owners)
                for entry in sorted(self.functions)
            ]
        }

    def metadata_for(self, entry):
        return self.metadata_item(entry)
