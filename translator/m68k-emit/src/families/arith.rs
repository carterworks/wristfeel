use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, dst, ea_preload_addr, ea_read_modify, ea_write, flag_add, flag_cmp,
    flag_sub, mask_result, materialize, materialize_expression, sign_extend_word, src,
};

fn binary(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn, adding: bool) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    let source = materialize(ctx, flow, src(insn)?, size, None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination, size)?;
    let value = materialize(ctx, flow, destination, size, addr.clone(), "dst")?;
    let res;
    if adding {
        res = mask_result(ctx, &format!("{source} + {value}"), size, "res");
        flag_add(ctx, &source, &value, &res, size, None, false);
    } else {
        res = mask_result(ctx, &format!("{value} - {source}"), size, "res");
        flag_sub(ctx, &source, &value, &res, size, None, false);
    }
    ea_write(ctx, flow, destination, size, &res, addr)
}

fn address_binary(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    adding: bool,
) -> Result<(), EmitError> {
    let mut source = materialize(ctx, flow, src(insn)?, insn.size, None, "src")?;
    if insn.size == 2 {
        source = sign_extend_word(ctx, &source, "src");
    }
    let operator = if adding { "+" } else { "-" };
    let reg = dst(insn)?.reg;
    ctx.emit(format!("c->a[{reg}] = c->a[{reg}] {operator} {source};"));
    Ok(())
}

fn quick(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn, adding: bool) -> Result<(), EmitError> {
    let count = src(insn)?.value;
    let destination = dst(insn)?;
    if destination.mode == Mode::Areg {
        let operator = if adding { "+" } else { "-" };
        ctx.emit(format!("c->a[{}] {operator}= {count}u;", destination.reg));
        return Ok(());
    }
    let size = insn.size;
    let addr = ea_preload_addr(ctx, flow, destination, size)?;
    let value = materialize(ctx, flow, destination, size, addr.clone(), "dst")?;
    let literal = format!("{count}u");
    let res;
    if adding {
        res = mask_result(ctx, &format!("{value} + {count}u"), size, "res");
        flag_add(ctx, &literal, &value, &res, size, None, false);
    } else {
        res = mask_result(ctx, &format!("{value} - {count}u"), size, "res");
        flag_sub(ctx, &literal, &value, &res, size, None, false);
    }
    ea_write(ctx, flow, destination, size, &res, addr)
}

fn extended(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    adding: bool,
) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    let extend = materialize_expression(ctx, "c->x", "x");
    let source = materialize(ctx, flow, src(insn)?, size, None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination, size)?;
    let value = materialize(ctx, flow, destination, size, addr.clone(), "dst")?;
    let res;
    if adding {
        res = mask_result(ctx, &format!("{source} + {value} + {extend}"), size, "res");
        flag_add(ctx, &source, &value, &res, size, Some(&extend), true);
    } else {
        res = mask_result(ctx, &format!("{value} - {source} - {extend}"), size, "res");
        flag_sub(ctx, &source, &value, &res, size, Some(&extend), true);
    }
    ea_write(ctx, flow, destination, size, &res, addr)
}

pub fn emit_add(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, true)
}

pub fn emit_sub(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, false)
}

pub fn emit_adda(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    address_binary(ctx, flow, insn, true)
}

pub fn emit_suba(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    address_binary(ctx, flow, insn, false)
}

pub fn emit_addi(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, true)
}

pub fn emit_subi(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    binary(ctx, flow, insn, false)
}

pub fn emit_addq(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    quick(ctx, flow, insn, true)
}

pub fn emit_subq(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    quick(ctx, flow, insn, false)
}

pub fn emit_addx(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    extended(ctx, flow, insn, true)
}

pub fn emit_subx(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    extended(ctx, flow, insn, false)
}

fn compare(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let source = materialize(ctx, flow, src(insn)?, size, None, "src")?;
    let value = materialize(ctx, flow, dst(insn)?, size, None, "dst")?;
    let res = mask_result(ctx, &format!("{value} - {source}"), size, "res");
    flag_cmp(ctx, &source, &value, &res, size);
    Ok(())
}

pub fn emit_cmp(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    compare(ctx, flow, insn)
}

pub fn emit_cmpa(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let mut source = materialize(ctx, flow, src(insn)?, insn.size, None, "src")?;
    if insn.size == 2 {
        source = sign_extend_word(ctx, &source, "src");
    }
    let value = materialize_expression(ctx, &format!("c->a[{}]", dst(insn)?.reg), "dst");
    let res = mask_result(ctx, &format!("{value} - {source}"), 4, "res");
    flag_cmp(ctx, &source, &value, &res, 4);
    Ok(())
}

pub fn emit_cmpi(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    let source = materialize(ctx, flow, src(insn)?, size, None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination, size)?;
    let value = materialize(ctx, flow, destination, size, addr, "dst")?;
    let res = mask_result(ctx, &format!("{value} - {source}"), size, "res");
    flag_cmp(ctx, &source, &value, &res, size);
    Ok(())
}

pub fn emit_cmpm(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    compare(ctx, flow, insn)
}

pub fn emit_neg(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    let (addr, load) = ea_read_modify(ctx, flow, destination, size)?;
    let value = materialize_expression(ctx, &load, "src");
    let res = mask_result(ctx, &format!("0u - {value}"), size, "res");
    flag_sub(ctx, &value, "0u", &res, size, None, false);
    ea_write(ctx, flow, destination, size, &res, addr)
}

pub fn emit_negx(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    let extend = materialize_expression(ctx, "c->x", "x");
    let (addr, load) = ea_read_modify(ctx, flow, destination, size)?;
    let value = materialize_expression(ctx, &load, "src");
    let res = mask_result(ctx, &format!("0u - {value} - {extend}"), size, "res");
    flag_sub(ctx, &value, "0u", &res, size, Some(&extend), true);
    ea_write(ctx, flow, destination, size, &res, addr)
}
