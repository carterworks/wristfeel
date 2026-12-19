use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, dst, ea_read_modify, ea_write, mask_result, materialize,
    materialize_expression, src,
};

fn bit_mask(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<String, EmitError> {
    let bits: u32 = if insn.size == 4 { 0x1F } else { 7 };
    let source = src(insn)?;
    if source.mode == Mode::Imm {
        return Ok(format!("0x{:08X}u", 1u64 << (source.value & bits)));
    }
    let value = materialize(ctx, flow, source, insn.size, None, "bit")?;
    let mask = ctx.new_local("mask");
    ctx.emit(format!("uint32_t {mask} = 1u << ({value} & 0x{bits:X}u);"));
    Ok(mask)
}

pub fn emit_btst(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let mask = bit_mask(ctx, flow, insn)?;
    let value = materialize(ctx, flow, dst(insn)?, insn.size, None, "src")?;
    ctx.emit(format!("c->z = (uint8_t)(({value} & {mask}) == 0);"));
    Ok(())
}

fn high_bit_cycles(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    mask: &str,
) -> Result<(), EmitError> {
    if dst(insn)?.mode != Mode::Dreg {
        return Ok(());
    }
    let source = src(insn)?;
    if source.mode == Mode::Imm {
        if source.value & 0x10 != 0 {
            ctx.add_cycles(flow, 2);
        }
        return Ok(());
    }
    ctx.add_cycles(flow, format!("({mask} >> 16) != 0 ? 2u : 0u"));
    Ok(())
}

fn modify(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    expression: fn(&str, &str) -> String,
) -> Result<(), EmitError> {
    let mask = bit_mask(ctx, flow, insn)?;
    high_bit_cycles(ctx, flow, insn, &mask)?;
    let destination = dst(insn)?;
    let (addr, load) = ea_read_modify(ctx, flow, destination, insn.size)?;
    let value = materialize_expression(ctx, &load, "src");
    ctx.emit(format!("c->z = (uint8_t)(({value} & {mask}) == 0);"));
    let res = mask_result(ctx, &expression(&value, &mask), insn.size, "res");
    ea_write(ctx, flow, destination, insn.size, &res, addr)
}

pub fn emit_bchg(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    modify(ctx, flow, insn, |value, mask| format!("{value} ^ {mask}"))
}

pub fn emit_bclr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    modify(ctx, flow, insn, |value, mask| format!("{value} & ~{mask}"))
}

pub fn emit_bset(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    modify(ctx, flow, insn, |value, mask| format!("{value} | {mask}"))
}
