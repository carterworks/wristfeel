//! Integer arithmetic (`families/arith.py`): ADD, SUB and CMP in all their
//! forms, NEG and NEGX.

use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, FlagInputs, Flow, Operand, Size, dst, ea_preload_addr, ea_read_modify,
    ea_write, flag_add, flag_cmp, flag_sub, mask_result, materialize, materialize_expression,
    sign_extend_word, size, src,
};

/// Whether an operation adds or subtracts; the Python passes `adding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Add,
    Subtract,
}

impl Direction {
    fn operator(self) -> &'static str {
        match self {
            Direction::Add => "+",
            Direction::Subtract => "-",
        }
    }
}

fn flags(ctx: &mut Ctx<'_>, direction: Direction, inputs: &FlagInputs<'_>) {
    match direction {
        Direction::Add => flag_add(ctx, inputs),
        Direction::Subtract => flag_sub(ctx, inputs),
    }
}

fn binary(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    direction: Direction,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let expression = match direction {
        Direction::Add => format!("{source} + {value}"),
        Direction::Subtract => format!("{value} - {source}"),
    };
    let res = mask_result(ctx, &expression, size, "res");
    let inputs = FlagInputs {
        src: &source,
        dst: &value,
        result: &res,
        size,
        extend: None,
        accumulate: false,
    };
    flags(ctx, direction, &inputs);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

fn address_binary(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    direction: Direction,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let mut source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    if size == Size::Word {
        source = sign_extend_word(ctx, &source, "src");
    }
    let operator = direction.operator();
    let reg = dst(insn)?.reg;
    ctx.emit(format!("c->a[{reg}] = c->a[{reg}] {operator} {source};"));
    Ok(())
}

fn quick(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    direction: Direction,
) -> Result<(), EmitError> {
    let count = src(insn)?.value;
    let destination = dst(insn)?;
    let operator = direction.operator();
    if destination.mode == Mode::Areg {
        ctx.emit(format!("c->a[{}] {operator}= {count}u;", destination.reg));
        return Ok(());
    }
    let size = size(insn)?;
    let destination = Operand::new(destination, size);
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let literal = format!("{count}u");
    let res = mask_result(ctx, &format!("{value} {operator} {literal}"), size, "res");
    let inputs = FlagInputs {
        src: &literal,
        dst: &value,
        result: &res,
        size,
        extend: None,
        accumulate: false,
    };
    flags(ctx, direction, &inputs);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

fn extended(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    direction: Direction,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let extend = materialize_expression(ctx, "c->x", "x");
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let expression = match direction {
        Direction::Add => format!("{source} + {value} + {extend}"),
        Direction::Subtract => format!("{value} - {source} - {extend}"),
    };
    let res = mask_result(ctx, &expression, size, "res");
    let inputs = FlagInputs {
        src: &source,
        dst: &value,
        result: &res,
        size,
        extend: Some(&extend),
        accumulate: true,
    };
    flags(ctx, direction, &inputs);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

pub(crate) fn emit_add(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_sub(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, Direction::Subtract)
}

pub(crate) fn emit_adda(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    address_binary(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_suba(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    address_binary(ctx, flow, insn, Direction::Subtract)
}

pub(crate) fn emit_addi(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_subi(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    binary(ctx, flow, insn, Direction::Subtract)
}

pub(crate) fn emit_addq(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    quick(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_subq(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    quick(ctx, flow, insn, Direction::Subtract)
}

pub(crate) fn emit_addx(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    extended(ctx, flow, insn, Direction::Add)
}

pub(crate) fn emit_subx(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    extended(ctx, flow, insn, Direction::Subtract)
}

/// CMP and CMPM: both operands read in order, no preloaded address.
fn compare(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = size(insn)?;
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let value = materialize(ctx, flow, Operand::new(dst(insn)?, size), None, "dst")?;
    let res = mask_result(ctx, &format!("{value} - {source}"), size, "res");
    flag_cmp(ctx, &source, &value, &res, size);
    Ok(())
}

pub(crate) fn emit_cmp(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    compare(ctx, flow, insn)
}

pub(crate) fn emit_cmpa(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let mut source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    if size == Size::Word {
        source = sign_extend_word(ctx, &source, "src");
    }
    let value = materialize_expression(ctx, &format!("c->a[{}]", dst(insn)?.reg), "dst");
    let res = mask_result(ctx, &format!("{value} - {source}"), Size::Long, "res");
    flag_cmp(ctx, &source, &value, &res, Size::Long);
    Ok(())
}

pub(crate) fn emit_cmpi(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let source = materialize(ctx, flow, Operand::new(src(insn)?, size), None, "src")?;
    let addr = ea_preload_addr(ctx, flow, destination)?;
    let value = materialize(ctx, flow, destination, addr.as_deref(), "dst")?;
    let res = mask_result(ctx, &format!("{value} - {source}"), size, "res");
    flag_cmp(ctx, &source, &value, &res, size);
    Ok(())
}

pub(crate) fn emit_cmpm(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    compare(ctx, flow, insn)
}

fn negate(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    insn: &Insn,
    extended: bool,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let extend = extended.then(|| materialize_expression(ctx, "c->x", "x"));
    let (addr, load) = ea_read_modify(ctx, flow, destination)?;
    let value = materialize_expression(ctx, &load, "src");
    let expression = match &extend {
        Some(extend) => format!("0u - {value} - {extend}"),
        None => format!("0u - {value}"),
    };
    let res = mask_result(ctx, &expression, size, "res");
    let inputs = FlagInputs {
        src: &value,
        dst: "0u",
        result: &res,
        size,
        extend: extend.as_deref(),
        accumulate: extended,
    };
    flag_sub(ctx, &inputs);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

pub(crate) fn emit_neg(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    negate(ctx, flow, insn, false)
}

pub(crate) fn emit_negx(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    negate(ctx, flow, insn, true)
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_subi() {
        let words = [0x0400, 0x0000];
        let expected = [
            "{",
            "  uint32_t src0 = 0x00u;",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(dst1 - src0) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)((uint64_t)(dst1) < ((uint64_t)(src0)));",
            "  c->v = (uint8_t)((((((uint32_t)(src0) ^ (uint32_t)(dst1)) & ((uint32_t)(res2) ^ (uint32_t)(dst1))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_addi() {
        let words = [0x0600, 0x0000];
        let expected = [
            "{",
            "  uint32_t src0 = 0x00u;",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(src0 + dst1) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)(((uint64_t)(src0) + (uint64_t)(dst1)) > 0x000000FFu);",
            "  c->v = (uint8_t)((((((uint32_t)(src0) ^ (uint32_t)(res2)) & ((uint32_t)(dst1) ^ (uint32_t)(res2))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_cmpi() {
        let words = [0x0C00, 0x0000];
        let expected = [
            "{",
            "  uint32_t src0 = 0x00u;",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(dst1 - src0) & 0x000000FFu;",
            "  c->c = (uint8_t)((uint64_t)(dst1) < (uint64_t)(src0));",
            "  c->v = (uint8_t)((((((uint32_t)(src0) ^ (uint32_t)(dst1)) & ((uint32_t)(res2) ^ (uint32_t)(dst1))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_negx() {
        let words = [0x4000];
        let expected = [
            "{",
            "  uint32_t x0 = c->x;",
            "  uint32_t src1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(0u - src1 - x0) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)((uint64_t)(0u) < ((uint64_t)(src1) + (uint64_t)(x0)));",
            "  c->v = (uint8_t)((((((uint32_t)(src1) ^ (uint32_t)(0u)) & ((uint32_t)(res2) ^ (uint32_t)(0u))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)(c->z && (((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_neg() {
        let words = [0x4400];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res1 = (uint32_t)(0u - src0) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)((uint64_t)(0u) < ((uint64_t)(src0)));",
            "  c->v = (uint8_t)((((((uint32_t)(src0) ^ (uint32_t)(0u)) & ((uint32_t)(res1) ^ (uint32_t)(0u))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res1) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res1) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res1) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_addq() {
        let words = [0x5000];
        let expected = [
            "{",
            "  uint32_t dst0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res1 = (uint32_t)(dst0 + 8u) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)(((uint64_t)(8u) + (uint64_t)(dst0)) > 0x000000FFu);",
            "  c->v = (uint8_t)((((((uint32_t)(8u) ^ (uint32_t)(res1)) & ((uint32_t)(dst0) ^ (uint32_t)(res1))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res1) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res1) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res1) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_subq() {
        let words = [0x5100];
        let expected = [
            "{",
            "  uint32_t dst0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res1 = (uint32_t)(dst0 - 8u) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)((uint64_t)(dst0) < ((uint64_t)(8u)));",
            "  c->v = (uint8_t)((((((uint32_t)(8u) ^ (uint32_t)(dst0)) & ((uint32_t)(res1) ^ (uint32_t)(dst0))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res1) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res1) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res1) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_sub() {
        let words = [0x9000];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(dst1 - src0) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)((uint64_t)(dst1) < ((uint64_t)(src0)));",
            "  c->v = (uint8_t)((((((uint32_t)(src0) ^ (uint32_t)(dst1)) & ((uint32_t)(res2) ^ (uint32_t)(dst1))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_suba() {
        let words = [0x90C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  uint32_t src1 = (uint32_t)(int32_t)(int16_t)(src0);",
            "  c->a[0] = c->a[0] - src1;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_subx() {
        let words = [0x9100];
        let expected = [
            "{",
            "  uint32_t x0 = c->x;",
            "  uint32_t src1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst2 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res3 = (uint32_t)(dst2 - src1 - x0) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)((uint64_t)(dst2) < ((uint64_t)(src1) + (uint64_t)(x0)));",
            "  c->v = (uint8_t)((((((uint32_t)(src1) ^ (uint32_t)(dst2)) & ((uint32_t)(res3) ^ (uint32_t)(dst2))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res3) >> 7) & 1);",
            "  c->z = (uint8_t)(c->z && (((uint32_t)(res3) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res3) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_cmp() {
        let words = [0xB000];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(dst1 - src0) & 0x000000FFu;",
            "  c->c = (uint8_t)((uint64_t)(dst1) < (uint64_t)(src0));",
            "  c->v = (uint8_t)((((((uint32_t)(src0) ^ (uint32_t)(dst1)) & ((uint32_t)(res2) ^ (uint32_t)(dst1))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_cmpa() {
        let words = [0xB0C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  uint32_t src1 = (uint32_t)(int32_t)(int16_t)(src0);",
            "  uint32_t dst2 = c->a[0];",
            "  uint32_t res3 = (uint32_t)(dst2 - src1) & 0xFFFFFFFFu;",
            "  c->c = (uint8_t)((uint64_t)(dst2) < (uint64_t)(src1));",
            "  c->v = (uint8_t)((((((uint32_t)(src1) ^ (uint32_t)(dst2)) & ((uint32_t)(res3) ^ (uint32_t)(dst2))) >> 31) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res3) >> 31) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res3) & 0xFFFFFFFFu) == 0));",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_cmpm() {
        let words = [0xB108];
        let expected = [
            "{",
            "  uint32_t ea1 = c->a[0];",
            "  c->a[0] += 1u;",
            "  uint32_t src0 = rd8(ea1);",
            "  uint32_t ea3 = c->a[0];",
            "  c->a[0] += 1u;",
            "  uint32_t dst2 = rd8(ea3);",
            "  uint32_t res4 = (uint32_t)(dst2 - src0) & 0x000000FFu;",
            "  c->c = (uint8_t)((uint64_t)(dst2) < (uint64_t)(src0));",
            "  c->v = (uint8_t)((((((uint32_t)(src0) ^ (uint32_t)(dst2)) & ((uint32_t)(res4) ^ (uint32_t)(dst2))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res4) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res4) & 0x000000FFu) == 0));",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_add() {
        let words = [0xD000];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res2 = (uint32_t)(src0 + dst1) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)(((uint64_t)(src0) + (uint64_t)(dst1)) > 0x000000FFu);",
            "  c->v = (uint8_t)((((((uint32_t)(src0) ^ (uint32_t)(res2)) & ((uint32_t)(dst1) ^ (uint32_t)(res2))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res2) >> 7) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res2) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res2) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_adda() {
        let words = [0xD0C0];
        let expected = [
            "{",
            "  uint32_t src0 = (c->d[0] & 0x0000FFFFu);",
            "  uint32_t src1 = (uint32_t)(int32_t)(int16_t)(src0);",
            "  c->a[0] = c->a[0] + src1;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_addx() {
        let words = [0xD100];
        let expected = [
            "{",
            "  uint32_t x0 = c->x;",
            "  uint32_t src1 = (c->d[0] & 0x000000FFu);",
            "  uint32_t dst2 = (c->d[0] & 0x000000FFu);",
            "  uint32_t res3 = (uint32_t)(src1 + dst2 + x0) & 0x000000FFu;",
            "  c->x = c->c = (uint8_t)(((uint64_t)(src1) + (uint64_t)(dst2) + (uint64_t)(x0)) > 0x000000FFu);",
            "  c->v = (uint8_t)((((((uint32_t)(src1) ^ (uint32_t)(res3)) & ((uint32_t)(dst2) ^ (uint32_t)(res3))) >> 7) & 1));",
            "  c->n = (uint8_t)(((uint32_t)(res3) >> 7) & 1);",
            "  c->z = (uint8_t)(c->z && (((uint32_t)(res3) & 0x000000FFu) == 0));",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | ((res3) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
