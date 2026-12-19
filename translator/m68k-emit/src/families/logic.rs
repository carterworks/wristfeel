//! Logical operations (`families/logic.py`): AND, OR, EOR with their
//! immediate forms, and NOT.

use m68k_core::Insn;

use crate::emit::{
    Ctx, EmitError, Flow, Operand, dst, ea_preload_addr, ea_read_modify, ea_write, mask_result,
    materialize, materialize_expression, set_logic_flags, size, src,
};

fn binary(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    operator: &str,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let res = mask_result(ctx, &format!("{source} {operator} {value}"), size, "res");
    set_logic_flags(ctx, &res, size);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

pub(crate) fn emit_and(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "&")
}

pub(crate) fn emit_andi(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "&")
}

pub(crate) fn emit_or(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "|")
}

pub(crate) fn emit_ori(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "|")
}

pub(crate) fn emit_eor(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "^")
}

pub(crate) fn emit_eori(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, "^")
}

pub(crate) fn emit_not(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let (addr, load) = ea_read_modify(ctx, flow, destination)?;
    let value = materialize_expression(ctx, &load, "src");
    let res = mask_result(ctx, &format!("~{value}"), size, "res");
    set_logic_flags(ctx, &res, size);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_ori() {
        let words = [0x0000, 0x0000];
        let expected = [
            "{",
            "  uint32_t src0 = 0x00u;",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(src0 | dst1) & 0x000000FFu;",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_andi() {
        let words = [0x0200, 0x0000];
        let expected = [
            "{",
            "  uint32_t src0 = 0x00u;",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(src0 & dst1) & 0x000000FFu;",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_eori() {
        let words = [0x0A00, 0x0000];
        let expected = [
            "{",
            "  uint32_t src0 = 0x00u;",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(src0 ^ dst1) & 0x000000FFu;",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_not() {
        let words = [0x4600];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res1 = (uint32_t)(~src0) & 0x000000FFu;",
            "  c->n = (uint8_t)(((uint32_t)(res1) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res1) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res1) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_or() {
        let words = [0x8000];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(src0 | dst1) & 0x000000FFu;",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_eor() {
        let words = [0xB100];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(src0 ^ dst1) & 0x000000FFu;",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_and() {
        let words = [0xC000];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(src0 & dst1) & 0x000000FFu;",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
