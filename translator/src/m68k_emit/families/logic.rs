use crate::m68k_core::Insn;

use crate::m68k_emit::emit::{
    Ctx, Flow, Operand, dst, ea_preload_addr, ea_read_modify, ea_write, mask_result, materialize,
    materialize_expression, set_logic_flags, size, src,
};
use crate::text::Error;

fn binary(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn, operator: &str) -> Result<(), Error> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let res = mask_result(ctx, &format!("{source} {operator} {value}"), size, "res");
    set_logic_flags(ctx, &res, size);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

pub(crate) fn emit_and(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, "&")
}

pub(crate) fn emit_andi(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, "&")
}

pub(crate) fn emit_or(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, "|")
}

pub(crate) fn emit_ori(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, "|")
}

pub(crate) fn emit_eor(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, "^")
}

pub(crate) fn emit_eori(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    binary(ctx, flow, insn, "^")
}

pub(crate) fn emit_not(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let (addr, load) = ea_read_modify(ctx, flow, destination)?;
    let value = materialize_expression(ctx, &load, "src");
    let res = mask_result(ctx, &format!("~{value}"), size, "res");
    set_logic_flags(ctx, &res, size);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}
