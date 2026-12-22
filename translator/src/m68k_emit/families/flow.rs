use crate::m68k_core::{Insn, Mode};

use crate::m68k_emit::emit::{
    Ctx, Flow, Operand, Size, condition, dst, ea_addr, ea_write, materialize_expression, src,
    target,
};
use crate::text::Error;

pub(crate) fn emit_bra(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    flow.goto(ctx, target(insn)?);
    Ok(())
}

pub(crate) fn emit_bcc(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let condition = condition(insn)?;
    let target = target(insn)?;
    let not_taken = if insn.length == 2 { -2 } else { 2 };
    ctx.add_cycles(flow, format!("({condition}) ? 0 : {not_taken}"));
    flow.branch_if(ctx, condition, target);
    flow.fallthrough(ctx);
    Ok(())
}

pub(crate) fn emit_bsr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    flow.call(ctx, target(insn)?, insn.addr + i64::from(insn.length));
    Ok(())
}

pub(crate) fn emit_dbcc(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let condition = condition(insn)?;
    let register = dst(insn)?.reg;
    let target = target(insn)?;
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
        target,
    );
    flow.fallthrough(ctx);
    Ok(())
}

pub(crate) fn emit_scc(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let condition = condition(insn)?;
    let destination = Operand::new(dst(insn)?, Size::Byte);
    let addr = if destination.ea().mode == Mode::Dreg {
        if insn.cond != Some(0) {
            ctx.add_cycles(flow, format!("({condition}) ? 2 : 0"));
        }
        None
    } else {
        Some(ea_addr(ctx, flow, destination)?)
    };
    let value = materialize_expression(ctx, &format!("({condition}) ? 0xFFu : 0u"), "value");
    ea_write(ctx, flow, destination, &value, addr.as_deref())
}

pub(crate) fn emit_jmp(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    match insn.target {
        Some(target) => flow.goto(ctx, target),
        None => {
            let address = ea_addr(ctx, flow, Operand::new(src(insn)?, Size::Long))?;
            flow.jump_indirect(ctx, &address);
        }
    }
    Ok(())
}

pub(crate) fn emit_jsr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let return_addr = insn.addr + i64::from(insn.length);
    match insn.target {
        Some(target) => flow.call(ctx, target, return_addr),
        None => {
            let address = ea_addr(ctx, flow, Operand::new(src(insn)?, Size::Long))?;
            flow.call_indirect(ctx, &address, return_addr);
        }
    }
    Ok(())
}

pub(crate) fn emit_rts(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), Error> {
    let return_addr = ctx.new_local("ret");
    ctx.emit(format!("uint32_t {return_addr} = rd32(c->a[7]);"));
    ctx.emit("c->a[7] += 4;");
    flow.ret(ctx, &return_addr);
    Ok(())
}

pub(crate) fn emit_nop(
    _ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), Error> {
    Ok(())
}
