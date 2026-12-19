use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, dst, ea_read_modify, ea_write, mask_result, materialize,
    materialize_expression, src,
};

struct Operands {
    src: String,
    dst: String,
    extend: String,
    addr: Option<String>,
}

fn operands(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<Operands, EmitError> {
    let source = materialize(ctx, flow, src(insn)?, 1, None, "src")?;
    let (addr, load) = ea_read_modify(ctx, flow, dst(insn)?, 1)?;
    let destination = materialize_expression(ctx, &load, "dst");
    let extend = materialize_expression(ctx, "c->x", "x");
    Ok(Operands {
        src: source,
        dst: destination,
        extend,
        addr,
    })
}

fn decimal_add(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let Operands {
        src,
        dst: value,
        extend,
        addr,
    } = operands(ctx, flow, insn)?;
    let low = materialize_expression(
        ctx,
        &format!("({src} & 0x0Fu) + ({value} & 0x0Fu) + {extend}"),
        "low",
    );
    let inverted = materialize_expression(ctx, &format!("~{low}"), "inverted");
    let res = materialize_expression(ctx, &low, "res");
    ctx.emit(format!("if ({res} > 9u) {res} += 6u;"));
    ctx.emit(format!("{res} += ({src} & 0xF0u) + ({value} & 0xF0u);"));
    let carry = materialize_expression(ctx, &format!("({res} > 0x99u)"), "carry");
    ctx.emit(format!("if ({carry}) {res} -= 0xA0u;"));
    let out = mask_result(ctx, &res, 1, "out");
    ctx.emit(format!(
        "c->v = (uint8_t)((({inverted} & {res}) >> 7) & 1u);"
    ));
    ctx.emit(format!("c->n = (uint8_t)(({res} >> 7) & 1u);"));
    ctx.emit(format!("c->z = (uint8_t)(c->z && ({out} == 0));"));
    ctx.emit(format!("c->x = c->c = (uint8_t){carry};"));
    ea_write(ctx, flow, dst(insn)?, 1, &out, addr)
}

fn decimal_subtract(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let Operands {
        src,
        dst: value,
        extend,
        addr,
    } = operands(ctx, flow, insn)?;
    let low = materialize_expression(
        ctx,
        &format!("({value} & 0x0Fu) - ({src} & 0x0Fu) - {extend}"),
        "low",
    );
    let inverted = materialize_expression(ctx, &format!("~{low}"), "inverted");
    let res = materialize_expression(ctx, &low, "res");
    ctx.emit(format!("if ({res} > 9u) {res} -= 6u;"));
    ctx.emit(format!("{res} += ({value} & 0xF0u) - ({src} & 0xF0u);"));
    let carry = materialize_expression(ctx, &format!("({res} > 0x99u)"), "carry");
    ctx.emit(format!("if ({carry}) {res} += 0xA0u;"));
    let out = mask_result(ctx, &res, 1, "out");
    ctx.emit(format!(
        "c->v = (uint8_t)((({inverted} & {out}) >> 7) & 1u);"
    ));
    ctx.emit(format!("c->n = (uint8_t)(({out} >> 7) & 1u);"));
    ctx.emit(format!("c->z = (uint8_t)(c->z && ({out} == 0));"));
    ctx.emit(format!("c->x = c->c = (uint8_t){carry};"));
    ea_write(ctx, flow, dst(insn)?, 1, &out, addr)
}

pub fn emit_abcd(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    decimal_add(ctx, flow, insn)
}

pub fn emit_sbcd(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    decimal_subtract(ctx, flow, insn)
}

pub fn emit_nbcd(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let destination = dst(insn)?;
    let (addr, load) = ea_read_modify(ctx, flow, destination, 1)?;
    let value = materialize_expression(ctx, &load, "dst");
    let extend = materialize_expression(ctx, "c->x", "x");
    let raw = mask_result(ctx, &format!("0x9Au - {value} - {extend}"), 1, "raw");
    let changed = ctx.new_local("changed");
    ctx.emit(format!("uint32_t {changed} = ({raw} != 0x9Au);"));
    let res = materialize_expression(ctx, &raw, "res");
    ctx.emit(format!(
        "if (({res} & 0x0Fu) == 0x0Au) {res} = ({res} & 0xF0u) + 0x10u;"
    ));
    let out = mask_result(ctx, &res, 1, "out");
    let inverted = materialize_expression(ctx, &format!("~{raw}"), "inverted");
    ctx.emit(format!(
        "c->v = (uint8_t)({changed} ? ((({inverted} & {out}) >> 7) & 1u) : 0u);"
    ));
    ctx.emit(format!(
        "c->n = (uint8_t)({changed} ? (({out} >> 7) & 1u) : 1u);"
    ));
    ctx.emit(format!(
        "c->z = (uint8_t)({changed} ? (c->z && ({out} == 0)) : c->z);"
    ));
    ctx.emit(format!("c->x = c->c = (uint8_t){changed};"));
    if destination.mode == Mode::Dreg {
        let reg = destination.reg;
        ctx.emit(format!(
            "if ({changed}) c->d[{reg}] = (c->d[{reg}] & 0xFFFFFF00u) | ({out} & 0xFFu);"
        ));
    } else {
        let addr = addr.as_deref().unwrap_or("None");
        ctx.emit(format!("if ({changed}) wr8({addr}, {out});"));
    }
    Ok(())
}
