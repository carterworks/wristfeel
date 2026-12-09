class Unsupported(Exception):
    pass


def size_mask(size):
    return (1 << (size * 8)) - 1


def mask_literal(size):
    return f"0x{size_mask(size):08X}u"


def _u32(value):
    return f"0x{value & 0xFFFFFFFF:08X}u"


def _constant(value, size):
    return f"0x{value & size_mask(size):0{size * 2}X}u"


class Ctx:
    def __init__(self, insn, flow):
        self.insn = insn
        self.flow = flow
        self.lines = []
        self._next_local = 0

    def emit(self, line):
        self.lines.append(line)

    def new(self, hint):
        name = f"{hint}{self._next_local}"
        self._next_local += 1
        return name

    def add_cycles(self, amount):
        self.flow.add_extra_cycles(self, amount)


_EMITTERS = {}


def op(*names):
    def register(function):
        for name in names:
            _EMITTERS[name] = function
        return function
    return register


def is_supported_op(name):
    return name in _EMITTERS


def supported(insn):
    return insn.op in _EMITTERS


def emit_insn(insn, flow):
    emitter = _EMITTERS.get(insn.op)
    if emitter is None:
        raise Unsupported(f"no emitter for {insn.op!r}")
    ctx = Ctx(insn, flow)
    emitter(ctx, insn)
    if insn.flow == "next":
        flow.fallthrough(ctx)
    return ["{"] + ["  " + line for line in ctx.lines] + ["}"]


class Flow:
    def add_extra_cycles(self, ctx, amount):
        ctx.emit(f"c->pending += ({amount}) * 7;")

    def pc_relative(self, value):
        return value

    def after_sr_write(self, ctx, next_pc):
        pass

    def goto(self, ctx, target):
        raise NotImplementedError

    def branch_if(self, ctx, cond_c_expr, target):
        raise NotImplementedError

    def call(self, ctx, target, return_addr):
        raise NotImplementedError

    def call_indirect(self, ctx, addr_c_expr, return_addr):
        raise NotImplementedError

    def jump_indirect(self, ctx, addr_c_expr):
        raise NotImplementedError

    def ret(self, ctx, addr_c_expr):
        raise NotImplementedError

    def trap(self, ctx, reason):
        raise NotImplementedError

    def fallthrough(self, ctx):
        raise NotImplementedError


class TestFlow(Flow):
    def add_extra_cycles(self, ctx, amount):
        # The differential harness runs one instruction without INSN, so it
        # compares the extra cycles only and has no pending cost to flush.
        ctx.emit(f"c->cycles += ({amount}) * 7;")

    def goto(self, ctx, target):
        ctx.emit(f"c->pc = {_u32(target)};")
        ctx.emit("return;")

    def branch_if(self, ctx, cond_c_expr, target):
        ctx.emit(f"if ({cond_c_expr}) {{")
        ctx.emit(f"  c->pc = {_u32(target)};")
        ctx.emit("  return;")
        ctx.emit("}")

    def call(self, ctx, target, return_addr):
        ctx.emit("c->a[7] -= 4;")
        ctx.emit(f"wr32(c->a[7], {_u32(return_addr)});")
        ctx.emit(f"c->pc = {_u32(target)};")
        ctx.emit("return;")

    def call_indirect(self, ctx, addr_c_expr, return_addr):
        target = ctx.new("target")
        ctx.emit(f"uint32_t {target} = {addr_c_expr};")
        ctx.emit("c->a[7] -= 4;")
        ctx.emit(f"wr32(c->a[7], {_u32(return_addr)});")
        ctx.emit(f"c->pc = {target};")
        ctx.emit("return;")

    def jump_indirect(self, ctx, addr_c_expr):
        ctx.emit(f"c->pc = {addr_c_expr};")
        ctx.emit("return;")

    def ret(self, ctx, addr_c_expr):
        ctx.emit(f"c->pc = {addr_c_expr};")
        ctx.emit("return;")

    def trap(self, ctx, reason):
        ctx.emit(f'm68k_trap(c, 0x{ctx.insn.addr:06X}u, "{reason}");')

    def fallthrough(self, ctx):
        next_addr = ctx.insn.addr + ctx.insn.length
        ctx.emit(f"c->pc = {_u32(next_addr)};")


def _index_term(ea):
    register = "a" if ea.xareg else "d"
    base = f"c->{register}[{ea.xreg}]"
    if ea.xlong:
        return base
    return f"(uint32_t)(int32_t)(int16_t)({base} & 0xFFFFu)"


def ea_addr(ctx, ea, size):
    if ea.mode == "ind":
        return f"c->a[{ea.reg}]"
    if ea.mode == "postinc":
        address = ctx.new("ea")
        step = 2 if size == 1 and ea.reg == 7 else size
        ctx.emit(f"uint32_t {address} = c->a[{ea.reg}];")
        ctx.emit(f"c->a[{ea.reg}] += {step}u;")
        return address
    if ea.mode == "predec":
        step = 2 if size == 1 and ea.reg == 7 else size
        ctx.emit(f"c->a[{ea.reg}] -= {step}u;")
        return f"c->a[{ea.reg}]"
    if ea.mode == "disp":
        return f"(c->a[{ea.reg}] + {_u32(ea.disp)})"
    if ea.mode == "index":
        return f"(c->a[{ea.reg}] + {_u32(ea.disp)} + {_index_term(ea)})"
    if ea.mode == "pcdisp":
        return _u32(ctx.flow.pc_relative(ea.value))
    if ea.mode == "pcindex":
        return f"({_u32(ctx.flow.pc_relative(ea.value))} + {_index_term(ea)})"
    if ea.mode == "absw" or ea.mode == "absl":
        return _u32(ea.value)
    raise Unsupported(f"no address for mode {ea.mode!r}")


def ea_read(ctx, ea, size, addr=None):
    if ea.mode == "dreg":
        if size == 4:
            return f"c->d[{ea.reg}]"
        return f"(c->d[{ea.reg}] & {mask_literal(size)})"
    if ea.mode == "areg":
        if size == 4:
            return f"c->a[{ea.reg}]"
        return f"(c->a[{ea.reg}] & {mask_literal(size)})"
    if ea.mode == "imm":
        return _constant(ea.value, size)
    if addr is None:
        addr = ea_addr(ctx, ea, size)
    return f"rd{size * 8}({addr})"


def ea_write(ctx, ea, size, value, addr=None):
    if ea.mode == "dreg":
        if size == 4:
            ctx.emit(f"c->d[{ea.reg}] = {value};")
        else:
            keep = 0xFFFFFFFF ^ size_mask(size)
            ctx.emit(
                f"c->d[{ea.reg}] = (c->d[{ea.reg}] & 0x{keep:08X}u) | "
                f"(({value}) & {mask_literal(size)});"
            )
        return
    if ea.mode == "areg":
        if size == 4:
            ctx.emit(f"c->a[{ea.reg}] = {value};")
        else:
            ctx.emit(
                f"c->a[{ea.reg}] = (uint32_t)(int32_t)(int16_t)({value});"
            )
        return
    if ea.mode == "imm":
        raise Unsupported("write to an immediate operand")
    if addr is None:
        addr = ea_addr(ctx, ea, size)
    ctx.emit(f"wr{size * 8}({addr}, {value});")


def write_predecrement_long(ctx, addr, value):
    """Store a long operand after its predecrement address has been computed.

    The 68000 reaches the bus with the low word first, at the higher address.
    wr32 writes the high word first, which swaps the two bus cycles and is
    visible to hardware registers even though the final memory is identical.
    The value is materialized so both writes see the same source and the
    source read still happens before the destination address is computed.
    """
    stored = materialize_expression(ctx, value, hint="stored")
    ctx.emit(f"wr16(({addr}) + 2u, (uint16_t)({stored}));")
    ctx.emit(f"wr16({addr}, (uint16_t)({stored} >> 16));")


def ea_preload_addr(ctx, ea, size):
    if ea.mode in ("dreg", "areg", "imm"):
        return None
    return ea_addr(ctx, ea, size)


def ea_read_modify(ctx, ea, size):
    if ea.mode in ("dreg", "areg", "imm"):
        return None, ea_read(ctx, ea, size)
    addr = ea_addr(ctx, ea, size)
    return addr, ea_read(ctx, ea, size, addr)


def materialize(ctx, ea, size, addr=None, hint="value"):
    name = ctx.new(hint)
    ctx.emit(f"uint32_t {name} = {ea_read(ctx, ea, size, addr)};")
    return name


def materialize_expression(ctx, expression, hint="value"):
    name = ctx.new(hint)
    ctx.emit(f"uint32_t {name} = {expression};")
    return name


def sign_extend_word(ctx, value, hint="value"):
    name = ctx.new(hint)
    ctx.emit(f"uint32_t {name} = (uint32_t)(int32_t)(int16_t)({value});")
    return name


def mask_result(ctx, expression, size, hint="res"):
    name = ctx.new(hint)
    ctx.emit(
        f"uint32_t {name} = (uint32_t)({expression}) & {mask_literal(size)};"
    )
    return name


_CONDITIONS = (
    "1",
    "0",
    "(!c->c && !c->z)",
    "(c->c || c->z)",
    "!c->c",
    "c->c",
    "!c->z",
    "c->z",
    "!c->v",
    "c->v",
    "!c->n",
    "c->n",
    "!(c->n ^ c->v)",
    "(c->n ^ c->v)",
    "(!c->z && !(c->n ^ c->v))",
    "(c->z || (c->n ^ c->v))",
)


def cond_expr(cond):
    return _CONDITIONS[cond]


def set_nz(ctx, value, size, accumulate=False):
    bits = size * 8
    mask = mask_literal(size)
    ctx.emit(f"c->n = (uint8_t)(((uint32_t)({value}) >> {bits - 1}) & 1);")
    zero = f"(((uint32_t)({value}) & {mask}) == 0)"
    if accumulate:
        ctx.emit(f"c->z = (uint8_t)(c->z && {zero});")
    else:
        ctx.emit(f"c->z = (uint8_t)({zero});")


def set_vc_clear(ctx):
    ctx.emit("c->v = 0;")
    ctx.emit("c->c = 0;")


def set_logic_flags(ctx, value, size):
    set_nz(ctx, value, size)
    set_vc_clear(ctx)


def flag_add(ctx, src, dst, result, size, extend=None, accumulate=False):
    bits = size * 8
    mask = mask_literal(size)
    extra = "" if extend is None else f" + (uint64_t)({extend})"
    ctx.emit(
        f"c->x = c->c = (uint8_t)(((uint64_t)({src}) + (uint64_t)({dst})"
        f"{extra}) > {mask});"
    )
    ctx.emit(
        f"c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({result})) & "
        f"((uint32_t)({dst}) ^ (uint32_t)({result}))) >> {bits - 1}) & 1));"
    )
    set_nz(ctx, result, size, accumulate)


def flag_sub(ctx, src, dst, result, size, extend=None, accumulate=False):
    bits = size * 8
    extra = "" if extend is None else f" + (uint64_t)({extend})"
    ctx.emit(
        f"c->x = c->c = (uint8_t)((uint64_t)({dst}) < "
        f"((uint64_t)({src}){extra}));"
    )
    ctx.emit(
        f"c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({dst})) & "
        f"((uint32_t)({result}) ^ (uint32_t)({dst}))) >> {bits - 1}) & 1));"
    )
    set_nz(ctx, result, size, accumulate)


def flag_cmp(ctx, src, dst, result, size):
    bits = size * 8
    ctx.emit(f"c->c = (uint8_t)((uint64_t)({dst}) < (uint64_t)({src}));")
    ctx.emit(
        f"c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({dst})) & "
        f"((uint32_t)({result}) ^ (uint32_t)({dst}))) >> {bits - 1}) & 1));"
    )
    set_nz(ctx, result, size)
