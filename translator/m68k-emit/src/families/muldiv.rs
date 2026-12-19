//! Multiplication and division (`families/muldiv.py`): MULU, MULS, DIVU and
//! DIVS, with their data-dependent cycle counts.

use m68k_core::Insn;

use crate::emit::{
    CValue, Ctx, EmitError, Flow, Operand, Size, dst, materialize, set_nz, set_vc_clear, src,
};

/// Whether the operation is the unsigned (MULU, DIVU) or signed (MULS,
/// DIVS) form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Signedness {
    Unsigned,
    Signed,
}

/// Emits a branch-free population count of `expression` into a new
/// temporary named after `hint`; returns its name.
fn popcount(ctx: &mut Ctx<'_>, expression: &str, hint: &str) -> String {
    let total = ctx.new_local(hint);
    ctx.emit(format!("uint32_t {total} = {expression};"));
    ctx.emit(format!(
        "{total} = {total} - (({total} >> 1) & 0x55555555u);"
    ));
    ctx.emit(format!(
        "{total} = ({total} & 0x33333333u) + (({total} >> 2) & 0x33333333u);"
    ));
    ctx.emit(format!(
        "{total} = ({total} + ({total} >> 4)) & 0x0F0F0F0Fu;"
    ));
    ctx.emit(format!("{total} = ({total} * 0x01010101u) >> 24;"));
    total
}

fn multiply(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    signedness: Signedness,
) -> Result<(), EmitError> {
    let source = materialize(ctx, flow, Operand::new(src(insn)?, Size::Word), None, "src")?;
    let register = dst(insn)?.reg;
    let multiplier = match signedness {
        Signedness::Signed => {
            let multiplier = ctx.new_local("multiplier");
            ctx.emit(format!(
                "uint32_t {multiplier} = (uint32_t)(int32_t)(int16_t){source};"
            ));
            ctx.add_cycles(flow, format!("m68k_muls_extra_cycles((uint16_t){source})"));
            multiplier
        }
        Signedness::Unsigned => {
            let cycles = popcount(ctx, &source, "cycles");
            ctx.add_cycles(flow, format!("2 * {cycles}"));
            source
        }
    };
    let destination = ctx.new_local("dst");
    match signedness {
        Signedness::Signed => ctx.emit(format!(
            "uint32_t {destination} = (uint32_t)(int32_t)(int16_t)(c->d[{register}] & 0xFFFFu);"
        )),
        Signedness::Unsigned => ctx.emit(format!(
            "uint32_t {destination} = c->d[{register}] & 0xFFFFu;"
        )),
    }
    let result = ctx.new_local("res");
    ctx.emit(format!("uint32_t {result} = {multiplier} * {destination};"));
    ctx.emit(format!("c->d[{register}] = {result};"));
    set_nz(ctx, &result, Size::Long, false);
    set_vc_clear(ctx);
    Ok(())
}

fn indented_div_flags(ctx: &mut Ctx<'_>, value: &str, pad: &str) {
    ctx.indented(pad, |ctx| {
        set_nz(ctx, value, Size::Word, false);
        set_vc_clear(ctx);
    });
}

fn refresh_skip(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, divide_cycles: &str, pad: &str) {
    ctx.indented(pad, |ctx| {
        flow.refresh_skip(ctx, CValue::Expr(format!("7 * {divide_cycles}")), None);
    });
}

/// The temporaries both division forms share.
struct Division<'a> {
    source: &'a str,
    register: u8,
    quotient: &'a str,
    remainder: &'a str,
    dividend: &'a str,
}

fn signed_quotient(ctx: &mut Ctx<'_>, division: &Division<'_>) {
    let Division {
        source,
        register,
        quotient,
        remainder,
        dividend,
    } = *division;
    let special = ctx.new_local("special");
    ctx.emit(format!(
        "  uint32_t {special} = ({dividend} == 0x80000000u) && ({source} == 0xFFFFu);"
    ));
    let value = ctx.new_local("value");
    let divisor = ctx.new_local("divisor");
    ctx.emit(format!(
        "  int32_t {value} = {special} ? 0 : (int32_t){dividend};"
    ));
    ctx.emit(format!(
        "  int32_t {divisor} = {special} ? 1 : (int32_t)(int16_t){source};"
    ));
    ctx.emit(format!("  int32_t {quotient} = {value} / {divisor};"));
    ctx.emit(format!("  int32_t {remainder} = {value} % {divisor};"));
    ctx.emit(format!("  if ({special}) {{"));
    ctx.emit(format!("    c->d[{register}] = 0;"));
    ctx.emit("    c->n = 0;");
    ctx.emit("    c->z = 1;");
    ctx.emit("    c->v = 0;");
    ctx.emit("    c->c = 0;");
    ctx.emit(format!(
        "  }} else if ({quotient} < -32768 || {quotient} > 32767) {{"
    ));
    ctx.emit("    c->v = 1;");
    ctx.emit("  } else {");
    ctx.emit(format!(
        "    c->d[{register}] = (uint32_t)(uint16_t){quotient} | ((uint32_t){remainder} << 16);"
    ));
    indented_div_flags(ctx, quotient, "    ");
    ctx.emit("  }");
}

fn unsigned_quotient(ctx: &mut Ctx<'_>, division: &Division<'_>) {
    let Division {
        source,
        register,
        quotient,
        remainder,
        dividend,
    } = *division;
    ctx.emit(format!("  uint32_t {quotient} = {dividend} / {source};"));
    ctx.emit(format!("  uint32_t {remainder} = {dividend} % {source};"));
    ctx.emit(format!("  if ({quotient} > 0xFFFFu) {{"));
    ctx.emit("    c->v = 1;");
    ctx.emit("  } else {");
    ctx.emit(format!(
        "    c->d[{register}] = {quotient} | ({remainder} << 16);"
    ));
    indented_div_flags(ctx, quotient, "    ");
}

fn divide(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    signedness: Signedness,
) -> Result<(), EmitError> {
    let source = materialize(ctx, flow, Operand::new(src(insn)?, Size::Word), None, "src")?;
    let register = dst(insn)?.reg;
    let quotient = ctx.new_local("quotient");
    let remainder = ctx.new_local("remainder");
    ctx.emit(format!("if ({source} == 0) {{"));
    flow.trap(ctx, "division by zero");
    ctx.emit("} else {");
    let dividend = ctx.new_local("dividend");
    ctx.emit(format!("  uint32_t {dividend} = c->d[{register}];"));
    let divide_cycles = ctx.new_local("divide_cycles");
    let helper = match signedness {
        Signedness::Signed => "m68k_divs_cycles",
        Signedness::Unsigned => "m68k_divu_cycles",
    };
    ctx.emit(format!(
        "  unsigned {divide_cycles} = {helper}({dividend}, (uint16_t){source});"
    ));
    ctx.indented("  ", |ctx| ctx.add_cycles(flow, divide_cycles.as_str()));
    let division = Division {
        source: &source,
        register,
        quotient: &quotient,
        remainder: &remainder,
        dividend: &dividend,
    };
    match signedness {
        Signedness::Signed => {
            signed_quotient(ctx, &division);
            refresh_skip(ctx, flow, &divide_cycles, "  ");
        }
        Signedness::Unsigned => {
            unsigned_quotient(ctx, &division);
            refresh_skip(ctx, flow, &divide_cycles, "    ");
            ctx.emit("  }");
        }
    }
    ctx.emit("}");
    Ok(())
}

pub(crate) fn emit_mulu(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    multiply(ctx, flow, insn, Signedness::Unsigned)
}

pub(crate) fn emit_muls(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    multiply(ctx, flow, insn, Signedness::Signed)
}

pub(crate) fn emit_divu(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    divide(ctx, flow, insn, Signedness::Unsigned)
}

pub(crate) fn emit_divs(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    divide(ctx, flow, insn, Signedness::Signed)
}

#[cfg(test)]
mod tests {
    use m68k_core::Op;

    use super::*;

    #[test]
    fn popcount_names_its_temporary_and_folds_in_four_steps() {
        let insn = Insn::new(0, 2, Op::Mulu);
        let mut ctx = Ctx::for_insn(&insn);
        let total = popcount(&mut ctx, "src0", "cycles");
        assert_eq!(total, "cycles0");
        assert_eq!(ctx.lines().len(), 5);
        assert_eq!(ctx.lines()[0], "uint32_t cycles0 = src0;");
        assert_eq!(ctx.lines()[4], "cycles0 = (cycles0 * 0x01010101u) >> 24;");
    }

    #[test]
    fn indented_div_flags_pads_every_flag_line() {
        let insn = Insn::new(0, 2, Op::Divu);
        let mut ctx = Ctx::for_insn(&insn);
        indented_div_flags(&mut ctx, "q", "    ");
        assert_eq!(ctx.lines().len(), 4);
        assert!(ctx.lines().iter().all(|line| line.starts_with("    c->")));
    }
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_divu() {
        let words = [0x80C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  if (src0 == 0) {",
            "  m68k_trap(c, 0x001000u, \"division by zero\");",
            "  } else {",
            "    uint32_t dividend3 = c->d[0];",
            "    unsigned divide_cycles4 = m68k_divu_cycles(dividend3, (uint16_t)src0);",
            "    c->pending += (divide_cycles4) * 7;",
            "    uint32_t quotient1 = dividend3 / src0;",
            "    uint32_t remainder2 = dividend3 % src0;",
            "    if (quotient1 > 0xFFFFu) {",
            "      c->v = 1;",
            "    } else {",
            "      c->d[0] = quotient1 | (remainder2 << 16);",
            "      c->n = (uint8_t)(((uint32_t)(quotient1) >> 15) & 1);",
            "      c->z = (uint8_t)((((uint32_t)(quotient1) & 0x0000FFFFu) == 0));",
            "      c->v = 0;",
            "      c->c = 0;",
            "    }",
            "  }",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_divs() {
        let words = [0x81C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  if (src0 == 0) {",
            "  m68k_trap(c, 0x001000u, \"division by zero\");",
            "  } else {",
            "    uint32_t dividend3 = c->d[0];",
            "    unsigned divide_cycles4 = m68k_divs_cycles(dividend3, (uint16_t)src0);",
            "    c->pending += (divide_cycles4) * 7;",
            "    uint32_t special5 = (dividend3 == 0x80000000u) && (src0 == 0xFFFFu);",
            "    int32_t value6 = special5 ? 0 : (int32_t)dividend3;",
            "    int32_t divisor7 = special5 ? 1 : (int32_t)(int16_t)src0;",
            "    int32_t quotient1 = value6 / divisor7;",
            "    int32_t remainder2 = value6 % divisor7;",
            "    if (special5) {",
            "      c->d[0] = 0;",
            "      c->n = 0;",
            "      c->z = 1;",
            "      c->v = 0;",
            "      c->c = 0;",
            "    } else if (quotient1 < -32768 || quotient1 > 32767) {",
            "      c->v = 1;",
            "    } else {",
            "      c->d[0] = (uint32_t)(uint16_t)quotient1 | ((uint32_t)remainder2 << 16);",
            "      c->n = (uint8_t)(((uint32_t)(quotient1) >> 15) & 1);",
            "      c->z = (uint8_t)((((uint32_t)(quotient1) & 0x0000FFFFu) == 0));",
            "      c->v = 0;",
            "      c->c = 0;",
            "    }",
            "  }",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_mulu() {
        let words = [0xC0C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  uint32_t cycles1 = src0;",
            "  cycles1 = cycles1 - ((cycles1 >> 1) & 0x55555555u);",
            "  cycles1 = (cycles1 & 0x33333333u) + ((cycles1 >> 2) & 0x33333333u);",
            "  cycles1 = (cycles1 + (cycles1 >> 4)) & 0x0F0F0F0Fu;",
            "  cycles1 = (cycles1 * 0x01010101u) >> 24;",
            "  c->pending += (2 * cycles1) * 7;",
            "  uint32_t dst2 = c->d[0] & 0xFFFFu;",
            "  uint32_t res3 = src0 * dst2;",
            "  c->d[0] = res3;",
            "  c->n = (uint8_t)(((uint32_t)(res3) >> 31) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res3) & 0xFFFFFFFFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_muls() {
        let words = [0xC1C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  uint32_t multiplier1 = (uint32_t)(int32_t)(int16_t)src0;",
            "  c->pending += (m68k_muls_extra_cycles((uint16_t)src0)) * 7;",
            "  uint32_t dst2 = (uint32_t)(int32_t)(int16_t)(c->d[0] & 0xFFFFu);",
            "  uint32_t res3 = multiplier1 * dst2;",
            "  c->d[0] = res3;",
            "  c->n = (uint8_t)(((uint32_t)(res3) >> 31) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res3) & 0xFFFFFFFFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
