use m68k_core::Insn;

use crate::emit::{
    Ctx, EmitError, Flow, dst, ea_preload_addr, ea_read_modify, ea_write, mask_result, materialize,
    materialize_expression, set_logic_flags, src,
};

fn binary(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    operator: &str,
) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    let source = materialize(ctx, flow, src(insn)?, size, None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination, size)?;
    let value = materialize(ctx, flow, destination, size, addr.clone(), "dst")?;
    let res = mask_result(ctx, &format!("{source} {operator} {value}"), size, "res");
    set_logic_flags(ctx, &res, size);
    ea_write(ctx, flow, destination, size, &res, addr)
}

pub fn emit_and(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "&")
}

pub fn emit_andi(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "&")
}

pub fn emit_or(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "|")
}

pub fn emit_ori(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "|")
}

pub fn emit_eor(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "^")
}

pub fn emit_eori(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "^")
}

pub fn emit_not(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    let (addr, load) = ea_read_modify(ctx, flow, destination, size)?;
    let value = materialize_expression(ctx, &load, "src");
    let res = mask_result(ctx, &format!("~{value}"), size, "res");
    set_logic_flags(ctx, &res, size);
    ea_write(ctx, flow, destination, size, &res, addr)
}
