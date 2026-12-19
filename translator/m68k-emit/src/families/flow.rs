use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, cond, cond_expr, dst, ea_addr, ea_write, materialize_expression, src,
    target,
};

pub fn emit_bra(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    flow.goto(ctx, target(insn)?);
    Ok(())
}

pub fn emit_bcc(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let condition = cond_expr(cond(insn)?);
    let not_taken = if insn.length == 2 { -2 } else { 2 };
    ctx.add_cycles(flow, format!("({condition}) ? 0 : {not_taken}"));
    flow.branch_if(ctx, condition, target(insn)?);
    flow.fallthrough(ctx);
    Ok(())
}

pub fn emit_bsr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    flow.call(ctx, target(insn)?, insn.addr + i64::from(insn.length));
    Ok(())
}

pub fn emit_dbcc(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let condition = cond_expr(cond(insn)?);
    let register = dst(insn)?.reg;
    let count = ctx.new_local("count");
    ctx.emit(format!(
        "uint32_t {count} = (uint16_t)(c->d[{register}] - 1u);"
    ));
    ctx.emit(format!("if (!({condition})) {{"));
    ctx.emit(format!(
        "  c->d[{register}] = (c->d[{register}] & 0xFFFF0000u) | {count};"
    ));
    ctx.emit("}");
    ctx.add_cycles(
        flow,
        format!("({condition}) ? 0 : (({count} != 0xFFFFu) ? -2 : 2)"),
    );
    flow.branch_if(
        ctx,
        &format!("!({condition}) && ({count} != 0xFFFFu)"),
        target(insn)?,
    );
    flow.fallthrough(ctx);
    Ok(())
}

pub fn emit_scc(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let code = cond(insn)?;
    let condition = cond_expr(code);
    let destination = dst(insn)?;
    let addr = if destination.mode == Mode::Dreg {
        if code != 0 {
            ctx.add_cycles(flow, format!("({condition}) ? 2 : 0"));
        }
        None
    } else {
        Some(ea_addr(ctx, flow, destination, 1)?)
    };
    let value = materialize_expression(ctx, &format!("({condition}) ? 0xFFu : 0u"), "value");
    ea_write(ctx, flow, destination, 1, &value, addr)
}

pub fn emit_jmp(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    match insn.target {
        Some(target) => flow.goto(ctx, target),
        None => {
            let address = ea_addr(ctx, flow, src(insn)?, 4)?;
            flow.jump_indirect(ctx, &address);
        }
    }
    Ok(())
}

pub fn emit_jsr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let return_addr = insn.addr + i64::from(insn.length);
    match insn.target {
        Some(target) => flow.call(ctx, target, return_addr),
        None => {
            let address = ea_addr(ctx, flow, src(insn)?, 4)?;
            flow.call_indirect(ctx, &address, return_addr);
        }
    }
    Ok(())
}

pub fn emit_rts(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), EmitError> {
    let return_addr = ctx.new_local("ret");
    ctx.emit(format!("uint32_t {return_addr} = rd32(c->a[7]);"));
    ctx.emit("c->a[7] += 4;");
    flow.ret(ctx, &return_addr);
    Ok(())
}

pub fn emit_nop(_ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, _insn: &Insn) -> Result<(), EmitError> {
    Ok(())
}
