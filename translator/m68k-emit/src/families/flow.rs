//! Control flow (`families/flow.py`): BRA, Bcc, BSR, DBcc, Scc, JMP, JSR, RTS
//! and NOP. The transfers themselves are the flow's business.

use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, Operand, Size, condition, dst, ea_addr, ea_write, materialize_expression,
    src, target,
};

pub(crate) fn emit_bra(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    flow.goto(ctx, target(insn)?);
    Ok(())
}

pub(crate) fn emit_bcc(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let condition = condition(insn)?;
    let target = target(insn)?;
    let not_taken = if insn.length == 2 { -2 } else { 2 };
    ctx.add_cycles(flow, format!("({condition}) ? 0 : {not_taken}"));
    flow.branch_if(ctx, condition, target);
    flow.fallthrough(ctx);
    Ok(())
}

pub(crate) fn emit_bsr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    flow.call(ctx, target(insn)?, insn.addr + i64::from(insn.length));
    Ok(())
}

pub(crate) fn emit_dbcc(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let condition = condition(insn)?;
    let register = dst(insn)?.reg;
    let target = target(insn)?;
    let count = ctx.new_local("count");
    ctx.emit(format!(
        "uint32_t {count} = (uint16_t)(c->d[{register}] - 1u);"
    ));
    ctx.emit(format!("if (!({condition})) {{"));
    ctx.emit(format!(
        "  c->d[{register}] = (c->d[{register}] & 0xFFFF0000u) | {count};"
    ));
    ctx.emit("}");
    ctx.add_cycles(
        flow,
        format!("({condition}) ? 0 : (({count} != 0xFFFFu) ? -2 : 2)"),
    );
    flow.branch_if(
        ctx,
        &format!("!({condition}) && ({count} != 0xFFFFu)"),
        target,
    );
    flow.fallthrough(ctx);
    Ok(())
}

pub(crate) fn emit_scc(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let condition = condition(insn)?;
    let destination = Operand::new(dst(insn)?, Size::Byte);
    let addr = if destination.ea().mode == Mode::Dreg {
        if insn.cond != Some(0) {
            ctx.add_cycles(flow, format!("({condition}) ? 2 : 0"));
        }
        None
    } else {
        Some(ea_addr(ctx, flow, destination)?)
    };
    let value = materialize_expression(ctx, &format!("({condition}) ? 0xFFu : 0u"), "value");
    ea_write(ctx, flow, destination, &value, addr.as_deref())
}

pub(crate) fn emit_jmp(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    match insn.target {
        Some(target) => flow.goto(ctx, target),
        None => {
            let address = ea_addr(ctx, flow, Operand::new(src(insn)?, Size::Long))?;
            flow.jump_indirect(ctx, &address);
        }
    }
    Ok(())
}

pub(crate) fn emit_jsr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let return_addr = insn.addr + i64::from(insn.length);
    match insn.target {
        Some(target) => flow.call(ctx, target, return_addr),
        None => {
            let address = ea_addr(ctx, flow, Operand::new(src(insn)?, Size::Long))?;
            flow.call_indirect(ctx, &address, return_addr);
        }
    }
    Ok(())
}

pub(crate) fn emit_rts(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), EmitError> {
    let return_addr = ctx.new_local("ret");
    ctx.emit(format!("uint32_t {return_addr} = rd32(c->a[7]);"));
    ctx.emit("c->a[7] += 4;");
    flow.ret(ctx, &return_addr);
    Ok(())
}

pub(crate) fn emit_nop(
    _ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    _insn: &Insn,
) -> Result<(), EmitError> {
    Ok(())
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_nop() {
        let words = [0x4E71];
        let expected = ["{", "  c->pc = 0x00001002u;", "}"];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_rts() {
        let words = [0x4E75];
        let expected = [
            "{",
            "  uint32_t ret0 = rd32(c->a[7]);",
            "  c->a[7] += 4;",
            "  c->pc = ret0;",
            "  return;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_jsr() {
        let words = [0x4E90];
        let expected = [
            "{",
            "  uint32_t target0 = c->a[0];",
            "  c->a[7] -= 4;",
            "  wr32(c->a[7], 0x00001002u);",
            "  c->pc = target0;",
            "  return;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_jmp() {
        let words = [0x4ED0];
        let expected = ["{", "  c->pc = c->a[0];", "  return;", "}"];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_scc() {
        let words = [0x50C0];
        let expected = [
            "{",
            "  uint32_t value0 = (1) ? 0xFFu : 0u;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((value0) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_dbcc() {
        let words = [0x50C8, 0x0006];
        let expected = [
            "{",
            "  uint32_t count0 = (uint16_t)(c->d[0] - 1u);",
            "  if (!(1)) {",
            "    c->d[0] = (c->d[0] & 0xFFFF0000u) | count0;",
            "  }",
            "  c->pending += ((1) ? 0 : ((count0 != 0xFFFFu) ? -2 : 2)) * 7;",
            "  if (!(1) && (count0 != 0xFFFFu)) {",
            "    c->pc = 0x00001008u;",
            "    return;",
            "  }",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_bra() {
        let words = [0x6000, 0x0006];
        let expected = ["{", "  c->pc = 0x00001008u;", "  return;", "}"];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_bsr() {
        let words = [0x6100, 0x0006];
        let expected = [
            "{",
            "  c->a[7] -= 4;",
            "  wr32(c->a[7], 0x00001004u);",
            "  c->pc = 0x00001008u;",
            "  return;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_bcc() {
        let words = [0x6200, 0x0006];
        let expected = [
            "{",
            "  c->pending += (((!c->c && !c->z)) ? 0 : 2) * 7;",
            "  if ((!c->c && !c->z)) {",
            "    c->pc = 0x00001008u;",
            "    return;",
            "  }",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
