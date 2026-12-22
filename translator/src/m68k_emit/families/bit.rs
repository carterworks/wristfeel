use crate::m68k_core::{Insn, Mode};

use crate::m68k_emit::emit::{
    Ctx, Flow, Operand, Size, dst, ea_read_modify, ea_write, mask_result, materialize,
    materialize_expression, size, src,
};
use crate::text::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Flip,
    Clear,
    Set,
}

impl Change {
    fn expression(self, value: &str, mask: &str) -> String {
        match self {
            Change::Flip => format!("{value} ^ {mask}"),
            Change::Clear => format!("{value} & ~{mask}"),
            Change::Set => format!("{value} | {mask}"),
        }
    }
}

fn bit_number_mask(size: Size) -> u32 {
    if size == Size::Long { 0x1F } else { 7 }
}

fn bit_mask(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<String, Error> {
    let size = size(insn)?;
    let bits = bit_number_mask(size);
    let source = src(insn)?;
    if source.mode == Mode::Imm {
        return Ok(format!("0x{:08X}u", 1u64 << (source.value & bits)));
    }
    let value = materialize(ctx, flow, Operand::new(source, size), None, "bit")?;
    let mask = ctx.new_local("mask");
    ctx.emit(format!("uint32_t {mask} = 1u << ({value} & 0x{bits:X}u);"));
    Ok(mask)
}

pub(crate) fn emit_btst(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let mask = bit_mask(ctx, flow, insn)?;
    let value = materialize(
        ctx,
        flow,
        Operand::new(dst(insn)?, size(insn)?),
        None,
        "src",
    )?;
    ctx.emit(format!("c->z = (uint8_t)(({value} & {mask}) == 0);"));
    Ok(())
}

fn high_bit_cycles(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    mask: &str,
) -> Result<(), Error> {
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
    change: Change,
) -> Result<(), Error> {
    let mask = bit_mask(ctx, flow, insn)?;
    high_bit_cycles(ctx, flow, insn, &mask)?;
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let (addr, load) = ea_read_modify(ctx, flow, destination)?;
    let value = materialize_expression(ctx, &load, "src");
    ctx.emit(format!("c->z = (uint8_t)(({value} & {mask}) == 0);"));
    let res = mask_result(ctx, &change.expression(&value, &mask), size, "res");
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

pub(crate) fn emit_bchg(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    modify(ctx, flow, insn, Change::Flip)
}

pub(crate) fn emit_bclr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    modify(ctx, flow, insn, Change::Clear)
}

pub(crate) fn emit_bset(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    modify(ctx, flow, insn, Change::Set)
}
