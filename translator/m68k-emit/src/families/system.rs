//! System control (`families/system.py`): status register moves and
//! immediates, MOVE USP, RTE, RTR, CHK and the instructions that only trap.

use m68k_core::Insn;

use crate::emit::{
    CValue, Ctx, EmitError, Field, Flow, Operand, Size, dst, ea_read, ea_write, extra, materialize,
    materialize_expression, src,
};

/// How an immediate combines with CCR or SR (ORI, ANDI, EORI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Logic {
    Or,
    And,
    Eor,
}

impl Logic {
    fn operator(self) -> &'static str {
        match self {
            Logic::Or => "|",
            Logic::And => "&",
            Logic::Eor => "^",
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

fn write_ccr(ctx: &mut Ctx<'_>, value: &str) {
    let ccr = materialize_expression(ctx, &format!("(uint16_t)({value})"), "ccr");
    ctx.emit(format!("m68k_set_ccr(c, (uint16_t){ccr});"));
}

pub(crate) fn emit_move_from_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    ea_write(
        ctx,
        flow,
        Operand::new(dst(insn)?, Size::Word),
        "m68k_get_sr(c)",
        None,
    )
}

pub(crate) fn emit_move_to_ccr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let value = materialize(ctx, flow, Operand::new(src(insn)?, Size::Word), None, "src")?;
    write_ccr(ctx, &value);
    Ok(())
}

pub(crate) fn emit_move_to_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let value = materialize(ctx, flow, Operand::new(src(insn)?, Size::Word), None, "src")?;
    write_sr(ctx, flow, insn, &value);
    Ok(())
}

fn ccr_immediate(ctx: &mut Ctx<'_>, insn: &Insn, logic: Logic) -> Result<(), EmitError> {
    let value = src(insn)?.value & 0xFF;
    let operator = logic.operator();
    write_ccr(ctx, &format!("m68k_get_ccr(c) {operator} 0x{value:02X}u"));
    Ok(())
}

fn sr_immediate(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    logic: Logic,
) -> Result<(), EmitError> {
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

pub(crate) fn emit_ori_ccr(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    ccr_immediate(ctx, insn, Logic::Or)
}

pub(crate) fn emit_andi_ccr(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    ccr_immediate(ctx, insn, Logic::And)
}

pub(crate) fn emit_eori_ccr(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    ccr_immediate(ctx, insn, Logic::Eor)
}

pub(crate) fn emit_ori_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    sr_immediate(ctx, flow, insn, Logic::Or)
}

pub(crate) fn emit_andi_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    sr_immediate(ctx, flow, insn, Logic::And)
}

pub(crate) fn emit_eori_sr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    sr_immediate(ctx, flow, insn, Logic::Eor)
}

pub(crate) fn emit_rte(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), EmitError> {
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

pub(crate) fn emit_rtr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), EmitError> {
    let pc = ctx.new_local("pc");
    let ccr = ctx.new_local("ccr");
    ctx.emit(format!("uint16_t {ccr} = rd16(c->a[7]);"));
    ctx.emit(format!("uint32_t {pc} = rd32(c->a[7] + 2u);"));
    ctx.emit("c->a[7] += 6u;");
    ctx.emit(format!("m68k_set_ccr(c, {ccr});"));
    flow.ret(ctx, &pc);
    Ok(())
}

pub(crate) fn emit_trap(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let vector = extra(insn, Field::Vector, |extra| extra.vector)?;
    flow.trap(ctx, &format!("trap #{vector}"));
    Ok(())
}

pub(crate) fn emit_trapv(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), EmitError> {
    ctx.emit("if (c->v) {");
    flow.trap(ctx, "trapv");
    ctx.emit("}");
    Ok(())
}

pub(crate) fn emit_chk(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let bound = materialize(
        ctx,
        flow,
        Operand::new(src(insn)?, Size::Word),
        None,
        "bound",
    )?;
    let register = dst(insn)?.reg;
    let value = ctx.new_local("value");
    let signed = ctx.new_local("checked");
    ctx.emit(format!("uint32_t {value} = c->d[{register}] & 0xFFFFu;"));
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

pub(crate) fn emit_stop(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), EmitError> {
    flow.trap(ctx, "stop");
    Ok(())
}

pub(crate) fn emit_reset(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), EmitError> {
    flow.trap(ctx, "reset");
    Ok(())
}

pub(crate) fn emit_illegal(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), EmitError> {
    flow.trap(ctx, "illegal instruction");
    Ok(())
}

pub(crate) fn emit_move_usp(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logic_operators() {
        assert_eq!(Logic::Or.operator(), "|");
        assert_eq!(Logic::And.operator(), "&");
        assert_eq!(Logic::Eor.operator(), "^");
    }
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_trap() {
        let expected = ["{", "  m68k_trap(c, 0x001000u, \"trap #5\");", "}"];
        assert_eq!(emitted(&[0x4E45]), expected);
    }

    #[test]
    fn emit_stop() {
        let expected = ["{", "  m68k_trap(c, 0x001000u, \"stop\");", "}"];
        assert_eq!(emitted(&[0x4E72, 0x2700]), expected);
    }

    #[test]
    fn emit_reset() {
        let expected = [
            "{",
            "  m68k_trap(c, 0x001000u, \"reset\");",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&[0x4E70]), expected);
    }

    #[test]
    fn emit_illegal() {
        let expected = [
            "{",
            "  m68k_trap(c, 0x001000u, \"illegal instruction\");",
            "}",
        ];
        assert_eq!(emitted(&[0x4AFC]), expected);
    }

    #[test]
    fn emit_ori_ccr() {
        let words = [0x003C, 0x0000];
        let expected = [
            "{",
            "  uint32_t ccr0 = (uint16_t)(m68k_get_ccr(c) | 0x00u);",
            "  m68k_set_ccr(c, (uint16_t)ccr0);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_ori_sr() {
        let words = [0x007C, 0x0000];
        let expected = [
            "{",
            "  uint32_t sr0 = (uint16_t)(m68k_get_sr(c) | 0x0000u);",
            "  m68k_set_sr(c, (uint16_t)sr0);",
            "  if (sr0 & 0x8000u) c->s = (uint8_t)(c->s | 4u);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_andi_ccr() {
        let words = [0x023C, 0x0000];
        let expected = [
            "{",
            "  uint32_t ccr0 = (uint16_t)(m68k_get_ccr(c) & 0x00u);",
            "  m68k_set_ccr(c, (uint16_t)ccr0);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_andi_sr() {
        let words = [0x027C, 0x0000];
        let expected = [
            "{",
            "  uint32_t sr0 = (uint16_t)(m68k_get_sr(c) & 0x0000u);",
            "  m68k_set_sr(c, (uint16_t)sr0);",
            "  if (sr0 & 0x8000u) c->s = (uint8_t)(c->s | 4u);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_eori_ccr() {
        let words = [0x0A3C, 0x0000];
        let expected = [
            "{",
            "  uint32_t ccr0 = (uint16_t)(m68k_get_ccr(c) ^ 0x00u);",
            "  m68k_set_ccr(c, (uint16_t)ccr0);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_eori_sr() {
        let words = [0x0A7C, 0x0000];
        let expected = [
            "{",
            "  uint32_t sr0 = (uint16_t)(m68k_get_sr(c) ^ 0x0000u);",
            "  m68k_set_sr(c, (uint16_t)sr0);",
            "  if (sr0 & 0x8000u) c->s = (uint8_t)(c->s | 4u);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_move_from_sr() {
        let words = [0x40C0];
        let expected = [
            "{",
            "  c->d[0] = (c->d[0] & 0xFFFF0000u) | ((m68k_get_sr(c)) & 0x0000FFFFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_chk() {
        let words = [0x4180];
        let expected = [
            "{",
            "  uint32_t bound0 = (c->d[0] & 0x0000FFFFu);",
            "  uint32_t value1 = c->d[0] & 0xFFFFu;",
            "  int32_t checked2 = (int32_t)(int16_t)value1;",
            "  c->z = (uint8_t)(value1 == 0u);",
            "  c->v = 0;",
            "  c->c = 0;",
            "  if (checked2 < 0 || checked2 > (int32_t)(int16_t)bound0) {",
            "    c->n = (uint8_t)(checked2 < 0);",
            "  m68k_trap(c, 0x001000u, \"chk\");",
            "  }",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_move_to_ccr() {
        let words = [0x44C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  uint32_t ccr1 = (uint16_t)(src0);",
            "  m68k_set_ccr(c, (uint16_t)ccr1);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_move_to_sr() {
        let words = [0x46C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  uint32_t sr1 = (uint16_t)(src0);",
            "  m68k_set_sr(c, (uint16_t)sr1);",
            "  if (sr1 & 0x8000u) c->s = (uint8_t)(c->s | 4u);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_move_usp() {
        let words = [0x4E60];
        let expected = ["{", "  c->usp = c->a[0];", "  c->pc = 0x00001002u;", "}"];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_rte() {
        let words = [0x4E73];
        let expected = [
            "{",
            "  uint16_t sr1 = rd16(c->a[7]);",
            "  uint32_t pc0 = rd32(c->a[7] + 2u);",
            "  c->a[7] += 6u;",
            "  m68k_set_sr(c, (uint16_t)sr1);",
            "  if (sr1 & 0x8000u) c->s = (uint8_t)(c->s | 4u);",
            "  c->pc = pc0;",
            "  return;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_trapv() {
        let words = [0x4E76];
        let expected = [
            "{",
            "  if (c->v) {",
            "  m68k_trap(c, 0x001000u, \"trapv\");",
            "  }",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_rtr() {
        let words = [0x4E77];
        let expected = [
            "{",
            "  uint16_t ccr1 = rd16(c->a[7]);",
            "  uint32_t pc0 = rd32(c->a[7] + 2u);",
            "  c->a[7] += 6u;",
            "  m68k_set_ccr(c, ccr1);",
            "  c->pc = pc0;",
            "  return;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
