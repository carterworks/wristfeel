//! Binary-coded decimal arithmetic (`families/bcd.py`): ABCD, SBCD and NBCD.

use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, Operand, Size, dst, ea_read_modify, ea_write, mask_result, materialize,
    materialize_expression, src,
};

/// The temporaries ABCD and SBCD start from, and the destination's
/// preloaded address.
struct Operands {
    src: String,
    dst: String,
    extend: String,
    addr: Option<String>,
}

fn operands(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<Operands, EmitError> {
    let source = materialize(ctx, flow, Operand::new(src(insn)?, Size::Byte), None, "src")?;
    let (addr, load) = ea_read_modify(ctx, flow, Operand::new(dst(insn)?, Size::Byte))?;
    let destination = materialize_expression(ctx, &load, "dst");
    let extend = materialize_expression(ctx, "c->x", "x");
    Ok(Operands {
        src: source,
        dst: destination,
        extend,
        addr,
    })
}

/// The steps in which ABCD and SBCD differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decimal {
    Add,
    Subtract,
}

fn decimal(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    operation: Decimal,
) -> Result<(), EmitError> {
    let Operands {
        src,
        dst: value,
        extend,
        addr,
    } = operands(ctx, flow, insn)?;
    let low_expression = match operation {
        Decimal::Add => format!("({src} & 0x0Fu) + ({value} & 0x0Fu) + {extend}"),
        Decimal::Subtract => format!("({value} & 0x0Fu) - ({src} & 0x0Fu) - {extend}"),
    };
    let low = materialize_expression(ctx, &low_expression, "low");
    let inverted = materialize_expression(ctx, &format!("~{low}"), "inverted");
    let res = materialize_expression(ctx, &low, "res");
    match operation {
        Decimal::Add => {
            ctx.emit(format!("if ({res} > 9u) {res} += 6u;"));
            ctx.emit(format!("{res} += ({src} & 0xF0u) + ({value} & 0xF0u);"));
        }
        Decimal::Subtract => {
            ctx.emit(format!("if ({res} > 9u) {res} -= 6u;"));
            ctx.emit(format!("{res} += ({value} & 0xF0u) - ({src} & 0xF0u);"));
        }
    }
    let carry = materialize_expression(ctx, &format!("({res} > 0x99u)"), "carry");
    let adjust = match operation {
        Decimal::Add => "-=",
        Decimal::Subtract => "+=",
    };
    ctx.emit(format!("if ({carry}) {res} {adjust} 0xA0u;"));
    let out = mask_result(ctx, &res, Size::Byte, "out");
    let flags_from = match operation {
        Decimal::Add => &res,
        Decimal::Subtract => &out,
    };
    ctx.emit(format!(
        "c->v = (uint8_t)((({inverted} & {flags_from}) >> 7) & 1u);"
    ));
    ctx.emit(format!("c->n = (uint8_t)(({flags_from} >> 7) & 1u);"));
    ctx.emit(format!("c->z = (uint8_t)(c->z && ({out} == 0));"));
    ctx.emit(format!("c->x = c->c = (uint8_t){carry};"));
    ea_write(
        ctx,
        flow,
        Operand::new(dst(insn)?, Size::Byte),
        &out,
        addr.as_deref(),
    )
}

pub(crate) fn emit_abcd(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    decimal(ctx, flow, insn, Decimal::Add)
}

pub(crate) fn emit_sbcd(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    decimal(ctx, flow, insn, Decimal::Subtract)
}

pub(crate) fn emit_nbcd(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let destination = dst(insn)?;
    let (addr, load) = ea_read_modify(ctx, flow, Operand::new(destination, Size::Byte))?;
    let value = materialize_expression(ctx, &load, "dst");
    let extend = materialize_expression(ctx, "c->x", "x");
    let raw = mask_result(
        ctx,
        &format!("0x9Au - {value} - {extend}"),
        Size::Byte,
        "raw",
    );
    let changed = ctx.new_local("changed");
    ctx.emit(format!("uint32_t {changed} = ({raw} != 0x9Au);"));
    let res = materialize_expression(ctx, &raw, "res");
    ctx.emit(format!(
        "if (({res} & 0x0Fu) == 0x0Au) {res} = ({res} & 0xF0u) + 0x10u;"
    ));
    let out = mask_result(ctx, &res, Size::Byte, "out");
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
        // Python formats a missing address (an address register or immediate
        // operand, which the decoder never gives NBCD) as `None`.
        let addr = addr.as_deref().unwrap_or("None");
        ctx.emit(format!("if ({changed}) wr8({addr}, {out});"));
    }
    Ok(())
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_nbcd() {
        let words = [0x4800];
        let expected = [
            "{",
            "  uint32_t dst0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t x1 = c->x;",
            "  uint32_t raw2 = (uint32_t)(0x9Au - dst0 - x1) & 0x000000FFu;",
            "  uint32_t changed3 = (raw2 != 0x9Au);",
            "  uint32_t res4 = raw2;",
            "  if ((res4 & 0x0Fu) == 0x0Au) res4 = (res4 & 0xF0u) + 0x10u;",
            "  uint32_t out5 = (uint32_t)(res4) & 0x000000FFu;",
            "  uint32_t inverted6 = ~raw2;",
            "  c->v = (uint8_t)(changed3 ? (((inverted6 & out5) >> 7) & 1u) : 0u);",
            "  c->n = (uint8_t)(changed3 ? ((out5 >> 7) & 1u) : 1u);",
            "  c->z = (uint8_t)(changed3 ? (c->z && (out5 == 0)) : c->z);",
            "  c->x = c->c = (uint8_t)changed3;",
            "  if (changed3) c->d[0] = (c->d[0] & 0xFFFFFF00u) | (out5 & 0xFFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_sbcd() {
        let words = [0x8100];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t x2 = c->x;",
            "  uint32_t low3 = (dst1 & 0x0Fu) - (src0 & 0x0Fu) - x2;",
            "  uint32_t inverted4 = ~low3;",
            "  uint32_t res5 = low3;",
            "  if (res5 > 9u) res5 -= 6u;",
            "  res5 += (dst1 & 0xF0u) - (src0 & 0xF0u);",
            "  uint32_t carry6 = (res5 > 0x99u);",
            "  if (carry6) res5 += 0xA0u;",
            "  uint32_t out7 = (uint32_t)(res5) & 0x000000FFu;",
            "  c->v = (uint8_t)(((inverted4 & out7) >> 7) & 1u);",
            "  c->n = (uint8_t)((out7 >> 7) & 1u);",
            "  c->z = (uint8_t)(c->z && (out7 == 0));",
            "  c->x = c->c = (uint8_t)carry6;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((out7) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_abcd() {
        let words = [0xC100];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t x2 = c->x;",
            "  uint32_t low3 = (src0 & 0x0Fu) + (dst1 & 0x0Fu) + x2;",
            "  uint32_t inverted4 = ~low3;",
            "  uint32_t res5 = low3;",
            "  if (res5 > 9u) res5 += 6u;",
            "  res5 += (src0 & 0xF0u) + (dst1 & 0xF0u);",
            "  uint32_t carry6 = (res5 > 0x99u);",
            "  if (carry6) res5 -= 0xA0u;",
            "  uint32_t out7 = (uint32_t)(res5) & 0x000000FFu;",
            "  c->v = (uint8_t)(((inverted4 & res5) >> 7) & 1u);",
            "  c->n = (uint8_t)((res5 >> 7) & 1u);",
            "  c->z = (uint8_t)(c->z && (out7 == 0));",
            "  c->x = c->c = (uint8_t)carry6;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((out7) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
