//! Data movement (`families/move.py`): MOVE, MOVEA, MOVEQ, LEA, PEA, CLR and
//! TST.

use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, Operand, Size, dst, ea_addr, ea_preload_addr, ea_write, materialize,
    materialize_expression, set_logic_flags, set_nz, set_vc_clear, size, src,
    write_predecrement_long,
};

pub(crate) fn emit_move(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    match addr {
        Some(addr) if size == Size::Long && destination.ea().mode == Mode::Predec => {
            write_predecrement_long(ctx, &addr, &source);
        }
        addr => ea_write(ctx, flow, destination, &source, addr.as_deref())?,
    }
    set_logic_flags(ctx, &source, size);
    Ok(())
}

pub(crate) fn emit_movea(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let reg = dst(insn)?.reg;
    if size == Size::Word {
        ctx.emit(format!(
            "c->a[{reg}] = (uint32_t)(int32_t)(int16_t)({source});"
        ));
    } else {
        ctx.emit(format!("c->a[{reg}] = {source};"));
    }
    Ok(())
}

pub(crate) fn emit_moveq(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let reg = dst(insn)?.reg;
    let literal = format!("0x{:08X}u", src(insn)?.value);
    let value = materialize_expression(ctx, &literal, "src");
    ctx.emit(format!("c->d[{reg}] = {value};"));
    set_logic_flags(ctx, &value, Size::Long);
    Ok(())
}

pub(crate) fn emit_lea(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let address = ea_addr(ctx, flow, Operand::new(src(insn)?, Size::Long))?;
    ctx.emit(format!("c->a[{}] = {address};", dst(insn)?.reg));
    Ok(())
}

pub(crate) fn emit_pea(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let expression = ea_addr(ctx, flow, Operand::new(src(insn)?, Size::Long))?;
    let address = materialize_expression(ctx, &expression, "addr");
    ctx.emit("c->a[7] -= 4;");
    ctx.emit(format!("wr32(c->a[7], {address});"));
    Ok(())
}

pub(crate) fn emit_clr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    ea_write(ctx, flow, Operand::new(dst(insn)?, size(insn)?), "0u", None)?;
    ctx.emit("c->n = 0;");
    ctx.emit("c->z = 1;");
    set_vc_clear(ctx);
    Ok(())
}

pub(crate) fn emit_tst(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let value = materialize(ctx, flow, Operand::new(dst(insn)?, size), None, "value")?;
    set_nz(ctx, &value, size, false);
    set_vc_clear(ctx);
    Ok(())
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_move() {
        let words = [0x1000];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((src0) & 0x000000FFu);",
            "  c->n = (uint8_t)(((uint32_t)(src0) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(src0) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_movea() {
        let words = [0x2040];
        let expected = [
            "{",
            "  uint32_t src0 = c->d[0];",
            "  c->a[0] = src0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_lea() {
        let words = [0x41D0];
        let expected = ["{", "  c->a[0] = c->a[0];", "  c->pc = 0x00001002u;", "}"];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_clr() {
        let words = [0x4200];
        let expected = [
            "{",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((0u) & 0x000000FFu);",
            "  c->n = 0;",
            "  c->z = 1;",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_pea() {
        let words = [0x4850];
        let expected = [
            "{",
            "  uint32_t addr0 = c->a[0];",
            "  c->a[7] -= 4;",
            "  wr32(c->a[7], addr0);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_tst() {
        let words = [0x4A00];
        let expected = [
            "{",
            "  uint32_t value0 = (c->d[0] & 0x000000FFu);",
            "  c->n = (uint8_t)(((uint32_t)(value0) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(value0) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_moveq() {
        let words = [0x7000];
        let expected = [
            "{",
            "  uint32_t src0 = 0x00000000u;",
            "  c->d[0] = src0;",
            "  c->n = (uint8_t)(((uint32_t)(src0) >> 31) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(src0) & 0xFFFFFFFFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
