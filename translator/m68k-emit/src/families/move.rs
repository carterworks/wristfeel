use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, dst, ea_addr, ea_preload_addr, ea_write, materialize,
    materialize_expression, set_logic_flags, set_nz, set_vc_clear, src, write_predecrement_long,
};

pub fn emit_move(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    let source = materialize(ctx, flow, src(insn)?, size, None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination, size)?;
    if size == 4 && destination.mode == Mode::Predec {
        write_predecrement_long(ctx, addr.as_deref().unwrap_or("None"), &source);
    } else {
        ea_write(ctx, flow, destination, size, &source, addr)?;
    }
    set_logic_flags(ctx, &source, size);
    Ok(())
}

pub fn emit_movea(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let source = materialize(ctx, flow, src(insn)?, size, None, "src")?;
    let reg = dst(insn)?.reg;
    if size == 2 {
        ctx.emit(format!(
            "c->a[{reg}] = (uint32_t)(int32_t)(int16_t)({source});"
        ));
    } else {
        ctx.emit(format!("c->a[{reg}] = {source};"));
    }
    Ok(())
}

pub fn emit_moveq(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let reg = dst(insn)?.reg;
    let literal = format!("0x{:08X}u", src(insn)?.value);
    let value = materialize_expression(ctx, &literal, "src");
    ctx.emit(format!("c->d[{reg}] = {value};"));
    set_logic_flags(ctx, &value, 4);
    Ok(())
}

pub fn emit_lea(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let address = ea_addr(ctx, flow, src(insn)?, 4)?;
    ctx.emit(format!("c->a[{}] = {address};", dst(insn)?.reg));
    Ok(())
}

pub fn emit_pea(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let expression = ea_addr(ctx, flow, src(insn)?, 4)?;
    let address = materialize_expression(ctx, &expression, "addr");
    ctx.emit("c->a[7] -= 4;");
    ctx.emit(format!("wr32(c->a[7], {address});"));
    Ok(())
}

pub fn emit_clr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    ea_write(ctx, flow, dst(insn)?, insn.size, "0u", None)?;
    ctx.emit("c->n = 0;");
    ctx.emit("c->z = 1;");
    set_vc_clear(ctx);
    Ok(())
}

pub fn emit_tst(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let value = materialize(ctx, flow, dst(insn)?, insn.size, None, "value")?;
    set_nz(ctx, &value, insn.size, false);
    set_vc_clear(ctx);
    Ok(())
}
