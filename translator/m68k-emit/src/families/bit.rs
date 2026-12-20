//! Single-bit operations (`families/bit.py`): BTST, BCHG, BCLR and BSET.

use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, Operand, Size, dst, ea_read_modify, ea_write, mask_result, materialize,
    materialize_expression, size, src,
};

/// How BCHG, BCLR and BSET combine the operand with the bit mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Flip,
    Clear,
    Set,
}

impl Change {
    fn expression(self, value: &str, mask: &str) -> String {
        match self {
            Change::Flip => format!("{value} ^ {mask}"),
            Change::Clear => format!("{value} & ~{mask}"),
            Change::Set => format!("{value} | {mask}"),
        }
    }
}

/// The bit number is taken modulo 32 for a data register (long) and modulo
/// 8 for memory (byte).
fn bit_number_mask(size: Size) -> u32 {
    if size == Size::Long { 0x1F } else { 7 }
}

fn bit_mask(ctx: &mut Ctx<'_>, flow: &dyn Flow, insn: &Insn) -> Result<String, EmitError> {
    let size = size(insn)?;
    let bits = bit_number_mask(size);
    let source = src(insn)?;
    if source.mode == Mode::Imm {
        return Ok(format!("0x{:08X}u", 1u64 << (source.value & bits)));
    }
    let value = materialize(ctx, flow, Operand::new(source, size), None, "bit")?;
    let mask = ctx.new_local("mask");
    ctx.emit(format!("uint32_t {mask} = 1u << ({value} & 0x{bits:X}u);"));
    Ok(mask)
}

pub(crate) fn emit_btst(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let mask = bit_mask(ctx, flow, insn)?;
    let value = materialize(
        ctx,
        flow,
        Operand::new(dst(insn)?, size(insn)?),
        None,
        "src",
    )?;
    ctx.emit(format!("c->z = (uint8_t)(({value} & {mask}) == 0);"));
    Ok(())
}

fn high_bit_cycles(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    mask: &str,
) -> Result<(), EmitError> {
    if dst(insn)?.mode != Mode::Dreg {
        return Ok(());
    }
    let source = src(insn)?;
    if source.mode == Mode::Imm {
        if source.value & 0x10 != 0 {
            ctx.add_cycles(flow, 2);
        }
        return Ok(());
    }
    ctx.add_cycles(flow, format!("({mask} >> 16) != 0 ? 2u : 0u"));
    Ok(())
}

fn modify(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    change: Change,
) -> Result<(), EmitError> {
    let mask = bit_mask(ctx, flow, insn)?;
    high_bit_cycles(ctx, flow, insn, &mask)?;
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    let (addr, load) = ea_read_modify(ctx, flow, destination)?;
    let value = materialize_expression(ctx, &load, "src");
    ctx.emit(format!("c->z = (uint8_t)(({value} & {mask}) == 0);"));
    let res = mask_result(ctx, &change.expression(&value, &mask), size, "res");
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

pub(crate) fn emit_bchg(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    modify(ctx, flow, insn, Change::Flip)
}

pub(crate) fn emit_bclr(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    modify(ctx, flow, insn, Change::Clear)
}

pub(crate) fn emit_bset(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    modify(ctx, flow, insn, Change::Set)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_expressions() {
        assert_eq!(Change::Flip.expression("v", "m"), "v ^ m");
        assert_eq!(Change::Clear.expression("v", "m"), "v & ~m");
        assert_eq!(Change::Set.expression("v", "m"), "v | m");
    }

    #[test]
    fn bit_number_mask_depends_on_the_size() {
        assert_eq!(bit_number_mask(Size::Long), 0x1F);
        assert_eq!(bit_number_mask(Size::Byte), 7);
    }
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_btst() {
        let words = [0x0100];
        let expected = [
            "{",
            "  uint32_t bit0 = c->d[0];",
            "  uint32_t mask1 = 1u << (bit0 & 0x1Fu);",
            "  uint32_t src2 = c->d[0];",
            "  c->z = (uint8_t)((src2 & mask1) == 0);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_bchg() {
        let words = [0x0140];
        let expected = [
            "{",
            "  uint32_t bit0 = c->d[0];",
            "  uint32_t mask1 = 1u << (bit0 & 0x1Fu);",
            "  c->pending += ((mask1 >> 16) != 0 ? 2u : 0u) * 7;",
            "  uint32_t src2 = c->d[0];",
            "  c->z = (uint8_t)((src2 & mask1) == 0);",
            "  uint32_t res3 = (uint32_t)(src2 ^ mask1) & 0xFFFFFFFFu;",
            "  c->d[0] = res3;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_bclr() {
        let words = [0x0180];
        let expected = [
            "{",
            "  uint32_t bit0 = c->d[0];",
            "  uint32_t mask1 = 1u << (bit0 & 0x1Fu);",
            "  c->pending += ((mask1 >> 16) != 0 ? 2u : 0u) * 7;",
            "  uint32_t src2 = c->d[0];",
            "  c->z = (uint8_t)((src2 & mask1) == 0);",
            "  uint32_t res3 = (uint32_t)(src2 & ~mask1) & 0xFFFFFFFFu;",
            "  c->d[0] = res3;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_bset() {
        let words = [0x01C0];
        let expected = [
            "{",
            "  uint32_t bit0 = c->d[0];",
            "  uint32_t mask1 = 1u << (bit0 & 0x1Fu);",
            "  c->pending += ((mask1 >> 16) != 0 ? 2u : 0u) * 7;",
            "  uint32_t src2 = c->d[0];",
            "  c->z = (uint8_t)((src2 & mask1) == 0);",
            "  uint32_t res3 = (uint32_t)(src2 | mask1) & 0xFFFFFFFFu;",
            "  c->d[0] = res3;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
