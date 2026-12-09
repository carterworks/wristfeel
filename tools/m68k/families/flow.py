from ..emit import cond_expr, ea_addr, ea_write, materialize_expression, op
from . import coverage_cases


def cases(rng):
    yield from coverage_cases("flow", rng)


@op("bra")
def emit_bra(ctx, insn):
    ctx.flow.goto(ctx, insn.target)


@op("bcc")
def emit_bcc(ctx, insn):
    cond = cond_expr(insn.cond)
    not_taken = -2 if insn.length == 2 else 2
    ctx.add_cycles(f"({cond}) ? 0 : {not_taken}")
    ctx.flow.branch_if(ctx, cond, insn.target)
    ctx.flow.fallthrough(ctx)


@op("bsr")
def emit_bsr(ctx, insn):
    ctx.flow.call(ctx, insn.target, insn.addr + insn.length)


@op("dbcc")
def emit_dbcc(ctx, insn):
    cond = cond_expr(insn.cond)
    register = insn.dst.reg
    count = ctx.new("count")
    ctx.emit(f"uint32_t {count} = (uint16_t)(c->d[{register}] - 1u);")
    ctx.emit(f"if (!({cond})) {{")
    ctx.emit(f"  c->d[{register}] = (c->d[{register}] & 0xFFFF0000u) | {count};")
    ctx.emit("}")
    ctx.add_cycles(f"({cond}) ? 0 : (({count} != 0xFFFFu) ? -2 : 2)")
    ctx.flow.branch_if(ctx, f"!({cond}) && ({count} != 0xFFFFu)", insn.target)
    ctx.flow.fallthrough(ctx)


@op("scc")
def emit_scc(ctx, insn):
    cond = cond_expr(insn.cond)
    if insn.dst.mode == "dreg":
        if insn.cond != 0:
            ctx.add_cycles(f"({cond}) ? 2 : 0")
        addr = None
    else:
        addr = ea_addr(ctx, insn.dst, 1)
    value = materialize_expression(ctx, f"({cond}) ? 0xFFu : 0u", hint="value")
    ea_write(ctx, insn.dst, 1, value, addr)


@op("jmp")
def emit_jmp(ctx, insn):
    if insn.target is not None:
        ctx.flow.goto(ctx, insn.target)
    else:
        ctx.flow.jump_indirect(ctx, ea_addr(ctx, insn.src, 4))


@op("jsr")
def emit_jsr(ctx, insn):
    return_addr = insn.addr + insn.length
    if insn.target is not None:
        ctx.flow.call(ctx, insn.target, return_addr)
    else:
        ctx.flow.call_indirect(ctx, ea_addr(ctx, insn.src, 4), return_addr)


@op("rts")
def emit_rts(ctx, insn):
    return_addr = ctx.new("ret")
    ctx.emit(f"uint32_t {return_addr} = rd32(c->a[7]);")
    ctx.emit("c->a[7] += 4;")
    ctx.flow.ret(ctx, return_addr)


@op("nop")
def emit_nop(ctx, insn):
    pass
