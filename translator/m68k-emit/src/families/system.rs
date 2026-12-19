use m68k_core::Insn;

use crate::emit::{
    CValue, Ctx, EmitError, Flow, dst, ea_read, ea_write, materialize, materialize_expression, src,
};

fn apply_sr(ctx: &mut Ctx<'_>, sr: &str) {
    ctx.emit(format!("m68k_set_sr(c, (uint16_t){sr});"));
    // struct cpu has no trace bit.  m68k_get_sr shifts c->s by 13, so bit 2 of
    // c->s reproduces the 68000's T1 bit in every SR read; the game never sets
    // it, and nothing but m68k_get_sr reads c->s.
    ctx.emit(format!("if ({sr} & 0x8000u) c->s = (uint8_t)(c->s | 4u);"));
}

fn write_sr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn, value: &str) {
    let sr = materialize_expression(ctx, &format!("(uint16_t)({value})"), "sr");
    apply_sr(ctx, &sr);
    flow.after_sr_write(ctx, CValue::Int(insn.addr + i64::from(insn.length)));
}

fn write_ccr(ctx: &mut Ctx<'_>, value: &str) {
    let ccr = materialize_expression(ctx, &format!("(uint16_t)({value})"), "ccr");
    ctx.emit(format!("m68k_set_ccr(c, (uint16_t){ccr});"));
}

pub fn emit_move_from_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    ea_write(ctx, flow, dst(insn)?, 2, "m68k_get_sr(c)", None)
}

pub fn emit_move_to_ccr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let value = materialize(ctx, flow, src(insn)?, 2, None, "src")?;
    write_ccr(ctx, &value);
    Ok(())
}

pub fn emit_move_to_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let value = materialize(ctx, flow, src(insn)?, 2, None, "src")?;
    write_sr(ctx, flow, insn, &value);
    Ok(())
}

fn ccr_immediate(ctx: &mut Ctx<'_>, insn: &Insn, operator: &str) -> Result<(), EmitError> {
    let value = src(insn)?.value & 0xFF;
    write_ccr(ctx, &format!("m68k_get_ccr(c) {operator} 0x{value:02X}u"));
    Ok(())
}

fn sr_immediate(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    operator: &str,
) -> Result<(), EmitError> {
    let value = src(insn)?.value & 0xFFFF;
    write_sr(
        ctx,
        flow,
        insn,
        &format!("m68k_get_sr(c) {operator} 0x{value:04X}u"),
    );
    Ok(())
}

pub fn emit_ori_ccr(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    ccr_immediate(ctx, insn, "|")
}

pub fn emit_andi_ccr(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    ccr_immediate(ctx, insn, "&")
}

pub fn emit_eori_ccr(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    ccr_immediate(ctx, insn, "^")
}

pub fn emit_ori_sr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    sr_immediate(ctx, flow, insn, "|")
}

pub fn emit_andi_sr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    sr_immediate(ctx, flow, insn, "&")
}

pub fn emit_eori_sr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    sr_immediate(ctx, flow, insn, "^")
}

pub fn emit_rte(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), EmitError> {
    let pc = ctx.new_local("pc");
    let sr = ctx.new_local("sr");
    ctx.emit(format!("uint16_t {sr} = rd16(c->a[7]);"));
    ctx.emit(format!("uint32_t {pc} = rd32(c->a[7] + 2u);"));
    ctx.emit("c->a[7] += 6u;");
    apply_sr(ctx, &sr);
    flow.after_sr_write(ctx, CValue::Expr(pc.clone()));
    flow.ret(ctx, &pc);
    Ok(())
}

pub fn emit_rtr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), EmitError> {
    let pc = ctx.new_local("pc");
    let ccr = ctx.new_local("ccr");
    ctx.emit(format!("uint16_t {ccr} = rd16(c->a[7]);"));
    ctx.emit(format!("uint32_t {pc} = rd32(c->a[7] + 2u);"));
    ctx.emit("c->a[7] += 6u;");
    ctx.emit(format!("m68k_set_ccr(c, {ccr});"));
    flow.ret(ctx, &pc);
    Ok(())
}

pub fn emit_trap(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let vector = insn
        .extra
        .vector
        .ok_or_else(|| EmitError::Malformed("trap has no vector".to_string()))?;
    flow.trap(ctx, &format!("trap #{vector}"));
    Ok(())
}

pub fn emit_trapv(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), EmitError> {
    ctx.emit("if (c->v) {");
    flow.trap(ctx, "trapv");
    ctx.emit("}");
    Ok(())
}

pub fn emit_chk(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let bound = materialize(ctx, flow, src(insn)?, 2, None, "bound")?;
    let value = ctx.new_local("value");
    let signed = ctx.new_local("checked");
    ctx.emit(format!(
        "uint32_t {value} = c->d[{}] & 0xFFFFu;",
        dst(insn)?.reg
    ));
    ctx.emit(format!("int32_t {signed} = (int32_t)(int16_t){value};"));
    ctx.emit(format!("c->z = (uint8_t)({value} == 0u);"));
    ctx.emit("c->v = 0;");
    ctx.emit("c->c = 0;");
    ctx.emit(format!(
        "if ({signed} < 0 || {signed} > (int32_t)(int16_t){bound}) {{"
    ));
    ctx.emit(format!("  c->n = (uint8_t)({signed} < 0);"));
    flow.trap(ctx, "chk");
    ctx.emit("}");
    Ok(())
}

pub fn emit_stop(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), EmitError> {
    flow.trap(ctx, "stop");
    Ok(())
}

pub fn emit_reset(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), EmitError> {
    flow.trap(ctx, "reset");
    Ok(())
}

pub fn emit_illegal(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), EmitError> {
    flow.trap(ctx, "illegal instruction");
    Ok(())
}

pub fn emit_move_usp(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    if insn.extra.to_usp == Some(true) {
        let value = ea_read(ctx, flow, src(insn)?, 4, None)?;
        ctx.emit(format!("c->usp = {value};"));
        Ok(())
    } else {
        ea_write(ctx, flow, dst(insn)?, 4, "c->usp", None)
    }
}
