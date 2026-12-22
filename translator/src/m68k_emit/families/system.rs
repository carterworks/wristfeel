use crate::m68k_core::Insn;

use crate::m68k_emit::emit::{
    CValue, Ctx, Field, Flow, Operand, Size, dst, ea_read, ea_write, extra, materialize,
    materialize_expression, src,
};
use crate::text::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Logic {
    Or,
    And,
}

impl Logic {
    fn operator(self) -> &'static str {
        match self {
            Logic::Or => "|",
            Logic::And => "&",
        }
    }
}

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

pub(crate) fn emit_move_from_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), Error> {
    ea_write(
        ctx,
        flow,
        Operand::new(dst(insn)?, Size::Word),
        "m68k_get_sr(c)",
        None,
    )
}

pub(crate) fn emit_move_to_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), Error> {
    let value = materialize(ctx, flow, Operand::new(src(insn)?, Size::Word), None, "src")?;
    write_sr(ctx, flow, insn, &value);
    Ok(())
}

fn sr_immediate(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    logic: Logic,
) -> Result<(), Error> {
    let value = src(insn)?.value & 0xFFFF;
    let operator = logic.operator();
    write_sr(
        ctx,
        flow,
        insn,
        &format!("m68k_get_sr(c) {operator} 0x{value:04X}u"),
    );
    Ok(())
}

pub(crate) fn emit_ori_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), Error> {
    sr_immediate(ctx, flow, insn, Logic::Or)
}

pub(crate) fn emit_andi_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), Error> {
    sr_immediate(ctx, flow, insn, Logic::And)
}

pub(crate) fn emit_rte(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, _insn: &Insn) -> Result<(), Error> {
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

pub(crate) fn emit_trap(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let vector = extra(insn, Field::Vector, |extra| extra.vector)?;
    flow.trap(ctx, &format!("trap #{vector}"));
    Ok(())
}

pub(crate) fn emit_move_usp(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), Error> {
    if insn.extra.to_usp == Some(true) {
        let value = ea_read(ctx, flow, Operand::new(src(insn)?, Size::Long), None)?;
        ctx.emit(format!("c->usp = {value};"));
        Ok(())
    } else {
        ea_write(
            ctx,
            flow,
            Operand::new(dst(insn)?, Size::Long),
            "c->usp",
            None,
        )
    }
}
