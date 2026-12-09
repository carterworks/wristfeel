"""Whole-program and single-instruction C generation for the Z80.

`ProgramFlow` keeps the generated code inside one C function and lets a `call`
be a push plus a `goto`; `ret` leaves the function and the runtime re-dispatches
on the saved PC.  `TestFlow` is the one-instruction mode: every transfer sets
`z->pc` and returns, so a differential harness can execute exactly one
instruction.
"""

from .emit import EmitError, emit_instruction


class ProgramFlow:
    def __init__(self, labels):
        self.labels = labels

    def finish(self, ctx, cost):
        _charge(ctx, cost, "")

    def jump(self, ctx, target, cost):
        if target not in self.labels:
            raise EmitError("jump to %04X, which is not a translated instruction"
                            % target)
        _charge(ctx, cost, "")
        ctx.emit("z->pc = 0x%04X;" % target)
        ctx.emit("goto L_%04X;" % target)

    def cond_jump(self, ctx, cond, target, taken, not_taken, wz=None):
        if target not in self.labels:
            raise EmitError("branch to %04X, which is not a translated instruction"
                            % target)
        ctx.emit("if (%s) {" % _cond_expr(cond))
        if wz is not None:
            ctx.emit("    z->wz = 0x%04X;" % wz)
        _charge(ctx, taken, "    ")
        ctx.emit("    z->pc = 0x%04X;" % target)
        ctx.emit("    goto L_%04X;" % target)
        ctx.emit("}")
        _charge(ctx, not_taken, "")

    def branch_raw(self, ctx, expr, target, taken, not_taken, wz=None):
        if target not in self.labels:
            raise EmitError("branch to %04X, which is not a translated instruction"
                            % target)
        ctx.emit("if (%s) {" % expr)
        if wz is not None:
            ctx.emit("    z->wz = 0x%04X;" % wz)
        _charge(ctx, taken, "    ")
        ctx.emit("    z->pc = 0x%04X;" % target)
        ctx.emit("    goto L_%04X;" % target)
        ctx.emit("}")
        _charge(ctx, not_taken, "")

    def call(self, ctx, target, ret, cost):
        if target not in self.labels:
            raise EmitError("call to %04X, which is not a translated instruction"
                            % target)
        ctx.emit("z80_push16(z, 0x%04X);" % ret)
        _charge(ctx, cost, "")
        ctx.emit("z->pc = 0x%04X;" % target)
        ctx.emit("goto L_%04X;" % target)

    def cond_call(self, ctx, cond, target, ret, taken, not_taken):
        if target not in self.labels:
            raise EmitError("call to %04X, which is not a translated instruction"
                            % target)
        ctx.emit("if (%s) {" % _cond_expr(cond))
        ctx.emit("    z80_push16(z, 0x%04X);" % ret)
        _charge(ctx, taken, "    ")
        ctx.emit("    z->pc = 0x%04X;" % target)
        ctx.emit("    goto L_%04X;" % target)
        ctx.emit("}")
        _charge(ctx, not_taken, "")

    def ret(self, ctx, cost):
        ctx.emit("z->pc = z80_pop16(z);")
        ctx.emit("z->wz = z->pc;")
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def cond_ret(self, ctx, cond, taken, not_taken):
        ctx.emit("if (%s) {" % _cond_expr(cond))
        ctx.emit("    z->pc = z80_pop16(z);")
        ctx.emit("    z->wz = z->pc;")
        _charge(ctx, taken, "    ")
        ctx.emit("    return;")
        ctx.emit("}")
        _charge(ctx, not_taken, "")

    def rst(self, ctx, target, ret, cost):
        ctx.emit("z80_push16(z, 0x%04X);" % ret)
        _charge(ctx, cost, "")
        ctx.emit("z->pc = 0x%04X;" % target)
        if target in self.labels:
            ctx.emit("goto L_%04X;" % target)
        else:
            ctx.emit("return;")

    def jump_indirect(self, ctx, expr, cost):
        ctx.emit("z->pc = %s;" % expr)
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def halt(self, ctx, next_addr, cost):
        ctx.emit("z->halted = 1;")
        ctx.emit("z->pc = 0x%04X;" % next_addr)
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def repeat(self, ctx, condition, target, base, extra, wz=None):
        if target not in self.labels:
            raise EmitError("repeat to %04X, which is not a translated instruction"
                            % target)
        _charge(ctx, base, "")
        ctx.emit("if (%s) {" % condition)
        if wz is not None:
            ctx.emit("    z->wz = 0x%04X;" % wz)
        _charge(ctx, extra, "    ")
        ctx.emit("    goto L_%04X;" % target)
        ctx.emit("}")


class TestFlow:
    def __init__(self, next_addr):
        self.next_addr = next_addr

    def finish(self, ctx, cost):
        ctx.emit("z->pc = 0x%04X;" % self.next_addr)
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def jump(self, ctx, target, cost):
        ctx.emit("z->pc = 0x%04X;" % target)
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def cond_jump(self, ctx, cond, target, taken, not_taken, wz=None):
        ctx.emit("if (%s) {" % _cond_expr(cond))
        if wz is not None:
            ctx.emit("    z->wz = 0x%04X;" % wz)
        ctx.emit("    z->pc = 0x%04X;" % target)
        _charge(ctx, taken, "    ")
        ctx.emit("} else {")
        ctx.emit("    z->pc = 0x%04X;" % self.next_addr)
        _charge(ctx, not_taken, "    ")
        ctx.emit("}")
        ctx.emit("return;")

    def branch_raw(self, ctx, expr, target, taken, not_taken, wz=None):
        ctx.emit("if (%s) {" % expr)
        if wz is not None:
            ctx.emit("    z->wz = 0x%04X;" % wz)
        ctx.emit("    z->pc = 0x%04X;" % target)
        _charge(ctx, taken, "    ")
        ctx.emit("} else {")
        ctx.emit("    z->pc = 0x%04X;" % self.next_addr)
        _charge(ctx, not_taken, "    ")
        ctx.emit("}")
        ctx.emit("return;")

    def call(self, ctx, target, ret, cost):
        ctx.emit("z80_push16(z, 0x%04X);" % ret)
        ctx.emit("z->pc = 0x%04X;" % target)
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def cond_call(self, ctx, cond, target, ret, taken, not_taken):
        ctx.emit("if (%s) {" % _cond_expr(cond))
        ctx.emit("    z80_push16(z, 0x%04X);" % ret)
        ctx.emit("    z->pc = 0x%04X;" % target)
        _charge(ctx, taken, "    ")
        ctx.emit("} else {")
        ctx.emit("    z->pc = 0x%04X;" % self.next_addr)
        _charge(ctx, not_taken, "    ")
        ctx.emit("}")
        ctx.emit("return;")

    def ret(self, ctx, cost):
        ctx.emit("z->pc = z80_pop16(z);")
        ctx.emit("z->wz = z->pc;")
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def cond_ret(self, ctx, cond, taken, not_taken):
        ctx.emit("if (%s) {" % _cond_expr(cond))
        ctx.emit("    z->pc = z80_pop16(z);")
        ctx.emit("    z->wz = z->pc;")
        _charge(ctx, taken, "    ")
        ctx.emit("} else {")
        ctx.emit("    z->pc = 0x%04X;" % self.next_addr)
        _charge(ctx, not_taken, "    ")
        ctx.emit("}")
        ctx.emit("return;")

    def rst(self, ctx, target, ret, cost):
        ctx.emit("z80_push16(z, 0x%04X);" % ret)
        ctx.emit("z->pc = 0x%04X;" % target)
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def jump_indirect(self, ctx, expr, cost):
        ctx.emit("z->pc = %s;" % expr)
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def halt(self, ctx, next_addr, cost):
        ctx.emit("z->halted = 1;")
        ctx.emit("z->pc = 0x%04X;" % next_addr)
        _charge(ctx, cost, "")
        ctx.emit("return;")

    def repeat(self, ctx, condition, target, base, extra, wz=None):
        ctx.emit("z->pc = 0x%04X;" % self.next_addr)
        _charge(ctx, base, "")
        ctx.emit("return;")


def _charge(ctx, cost, indent=""):
    if cost:
        ctx.emit("%sz->cycles += %d;" % (indent, cost))


class _CostProbe:
    """Collects the cycle costs an instruction hands to its flow."""

    def __init__(self):
        self.costs = []

    def __getattr__(self, name):
        positions = _FLOW_COSTS[name]

        def record(ctx, *args, **kwargs):
            self.costs.extend(args[i] for i in positions)
        return record


_FLOW_COSTS = {
    "finish": (0,), "jump": (1,), "cond_jump": (2, 3), "branch_raw": (2, 3),
    "call": (2,), "cond_call": (3, 4), "ret": (0,), "cond_ret": (1, 2),
    "rst": (2,), "jump_indirect": (1,), "halt": (1,), "repeat": (2,),
}


class _Precharged:
    """Charges the instruction's cheapest path before its body runs.

    The reference core counts an instruction's T-states before executing it, so
    its memory and port accesses (and the write times in ym.log) carry the
    instruction's end time, docs/z80_translator.md "Access timing".  Only the
    extra cycles of a taken branch or a repeat stay at the end.
    """

    def __init__(self, inner, base):
        self.inner = inner
        self.base = base

    def __getattr__(self, name):
        method = getattr(self.inner, name)
        positions = _FLOW_COSTS[name]

        def reduced(ctx, *args, **kwargs):
            args = list(args)
            for i in positions:
                args[i] -= self.base
            return method(ctx, *args, **kwargs)
        return reduced


def emit_precharged(insn, flow, mutable):
    probe = _CostProbe()
    emit_instruction(insn, probe, mutable)
    if not probe.costs:
        raise EmitError("instruction at %04X charges no cycles" % insn.addr)
    base = min(probe.costs)
    lines = emit_instruction(insn, _Precharged(flow, base), mutable)
    lines.insert(1, "    z->cycles += %d;" % base)
    return lines


def _cond_expr(cond):
    table = {
        "nz": "!(z->f & Z80_ZF)",
        "z": "(z->f & Z80_ZF)",
        "nc": "!(z->f & Z80_CF)",
        "c": "(z->f & Z80_CF)",
        "po": "!(z->f & Z80_PF)",
        "pe": "(z->f & Z80_PF)",
        "p": "!(z->f & Z80_SF)",
        "m": "(z->f & Z80_SF)",
    }
    if cond not in table:
        raise EmitError("unknown condition %s" % cond)
    return table[cond]


def program_lines(insns, mutable, function_name="z80_driver_run"):
    labels = set(insns)
    flow = ProgramFlow(labels)
    lines = ["void %s(struct z80 *z)" % function_name, "{"]
    lines.append("  switch (z->pc) {")
    for addr in sorted(labels):
        lines.append("  case 0x%04X: goto L_%04X;" % (addr, addr))
    lines.append('  default: z80_trap(z, "resume at untranslated address %04X", '
                 'z->pc);')
    lines.append("  }")
    for addr in sorted(insns):
        lines.append("L_%04X: Z80_CHECK(0x%04X);" % (addr, addr))
        lines.append("  {")
        lines.extend(emit_precharged(insns[addr], flow, mutable))
        lines.append("  }")
    lines.append("}")
    return lines


def one_lines(insn, mutable, function_name, at):
    flow = TestFlow(insn.next_addr)
    lines = ["void %s(struct z80 *z)" % function_name, "{"]
    lines.append("  switch (z->pc) {")
    lines.append("  case 0x%04X: goto L_%04X;" % (at, at))
    lines.append('  default: z80_trap(z, "one-instruction test at %04X", z->pc);')
    lines.append("  }")
    lines.append("L_%04X:" % at)
    lines.append("  {")
    lines.extend(emit_precharged(insn, flow, mutable))
    lines.append("  }")
    lines.append("}")
    return lines
