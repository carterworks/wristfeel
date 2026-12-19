//! Miscellaneous data operations (`families/misc.py`): MOVEM, MOVEP, LINK,
//! UNLK, SWAP, EXT, EXG and TAS.

use m68k_core::{EA, Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Field, Flow, Operand, Size, dst, ea_addr, ea_read_modify, ea_write, extra,
    materialize, materialize_expression, set_nz, set_vc_clear, size, src, u32_literal,
    write_predecrement_long,
};

/// Names register `index` of MOVEM's combined numbering: D0-D7 are 0-7,
/// A0-A7 are 8-15.
fn combined_register(index: u8) -> String {
    if index < 8 {
        format!("c->d[{index}]")
    } else {
        format!("c->a[{}]", index - 8)
    }
}

/// Names the register a register-direct operand refers to.
fn operand_register(ea: &EA) -> String {
    let file = if ea.mode == Mode::Areg { 'a' } else { 'd' };
    format!("c->{file}[{}]", ea.reg)
}

fn store_register(ctx: &mut Ctx<'_>, size: Size, address: &str, register: u8) {
    let value = combined_register(register);
    if size == Size::Word {
        ctx.emit(format!("wr16({address}, (uint16_t)({value}));"));
    } else {
        ctx.emit(format!("wr32({address}, {value});"));
    }
}

fn load_register(ctx: &mut Ctx<'_>, size: Size, address: &str, register: u8) {
    let target = combined_register(register);
    if size == Size::Word {
        ctx.emit(format!(
            "{target} = (uint32_t)(int32_t)(int16_t)rd16({address});"
        ));
    } else {
        ctx.emit(format!("{target} = rd32({address});"));
    }
}

/// The address of the `index`-th transfer of `size` above `base`.
fn offset_address(base: &str, index: usize, size: Size) -> String {
    if index == 0 {
        base.to_string()
    } else {
        format!("({base} + {}u)", index * usize::from(size.bytes()))
    }
}

fn movem_store(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
    registers: &[u8],
) -> Result<(), EmitError> {
    let (ea, size) = (operand.ea(), operand.size());
    let width = usize::from(size.bytes());
    if ea.mode == Mode::Predec {
        let base = materialize_expression(ctx, &format!("c->a[{}]", ea.reg), "base");
        for (index, &register) in registers.iter().enumerate() {
            let address = format!("({base} - {}u)", (index + 1) * width);
            if size == Size::Word {
                store_register(ctx, size, &address, register);
            } else {
                write_predecrement_long(ctx, &address, &combined_register(register));
            }
        }
        if !registers.is_empty() {
            ctx.emit(format!(
                "c->a[{}] = {base} - {}u;",
                ea.reg,
                registers.len() * width
            ));
        }
        return Ok(());
    }
    let expression = ea_addr(ctx, flow, operand)?;
    let base = materialize_expression(ctx, &expression, "base");
    for (index, &register) in registers.iter().enumerate() {
        store_register(ctx, size, &offset_address(&base, index, size), register);
    }
    Ok(())
}

fn movem_load(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
    registers: &[u8],
) -> Result<(), EmitError> {
    let (ea, size) = (operand.ea(), operand.size());
    let postincrement = ea.mode == Mode::Postinc;
    let base = if postincrement {
        materialize_expression(ctx, &format!("c->a[{}]", ea.reg), "base")
    } else {
        let expression = ea_addr(ctx, flow, operand)?;
        materialize_expression(ctx, &expression, "base")
    };
    for (index, &register) in registers.iter().enumerate() {
        load_register(ctx, size, &offset_address(&base, index, size), register);
    }
    if postincrement && !registers.is_empty() {
        ctx.emit(format!(
            "c->a[{}] = {base} + {}u;",
            ea.reg,
            registers.len() * usize::from(size.bytes())
        ));
    }
    Ok(())
}

fn to_mem(insn: &Insn) -> Result<bool, EmitError> {
    extra(insn, Field::ToMem, |extra| extra.to_mem)
}

pub(crate) fn emit_movem(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let registers = extra(insn, Field::Regs, |extra| extra.regs.as_deref())?;
    let per_register = if size == Size::Long { 8 } else { 4 };
    let extra_cycles = registers.len() as i64 * per_register;
    if extra_cycles != 0 {
        ctx.add_cycles(flow, extra_cycles);
    }
    if to_mem(insn)? {
        movem_store(ctx, flow, Operand::new(dst(insn)?, size), registers)?;
    } else {
        movem_load(ctx, flow, Operand::new(src(insn)?, size), registers)?;
    }
    if size == Size::Long {
        flow.refresh_skip(ctx, (7 * extra_cycles).into(), None);
    }
    Ok(())
}

pub(crate) fn emit_movep(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let to_memory = to_mem(insn)?;
    let operand = if to_memory { dst(insn)? } else { src(insn)? };
    let expression = ea_addr(ctx, flow, Operand::new(operand, size))?;
    let address = materialize_expression(ctx, &expression, "addr");
    let count: usize = if size == Size::Word { 2 } else { 4 };
    let location = |index: usize| {
        if index == 0 {
            address.clone()
        } else {
            format!("({address} + {}u)", index * 2)
        }
    };
    let shift_of = |index: usize| 8 * (count - 1 - index);
    if to_memory {
        let source = materialize(ctx, flow, Operand::new(src(insn)?, Size::Long), None, "src")?;
        for index in 0..count {
            ctx.emit(format!(
                "wr8({}, (uint8_t)({source} >> {}));",
                location(index),
                shift_of(index)
            ));
        }
        return Ok(());
    }
    let terms: Vec<String> = (0..count)
        .map(|index| {
            let term = format!("(uint32_t)rd8({})", location(index));
            match shift_of(index) {
                0 => term,
                shift => format!("({term} << {shift})"),
            }
        })
        .collect();
    let value = materialize_expression(ctx, &terms.join(" | "), "value");
    let target = operand_register(dst(insn)?);
    if size == Size::Word {
        ctx.emit(format!("{target} = ({target} & 0xFFFF0000u) | {value};"));
    } else {
        ctx.emit(format!("{target} = {value};"));
    }
    Ok(())
}

pub(crate) fn emit_link(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let register = src(insn)?.reg;
    let displacement = u32_literal(i64::from(extra(insn, Field::Disp, |extra| extra.disp)?));
    if register == 7 {
        ctx.emit("c->a[7] -= 4;");
        ctx.emit("wr32(c->a[7], c->a[7]);");
        ctx.emit(format!("c->a[7] = c->a[7] + {displacement};"));
        return Ok(());
    }
    let frame = materialize_expression(ctx, &format!("c->a[{register}]"), "frame");
    ctx.emit("c->a[7] -= 4;");
    ctx.emit(format!("wr32(c->a[7], {frame});"));
    ctx.emit(format!("c->a[{register}] = c->a[7];"));
    ctx.emit(format!("c->a[7] = c->a[7] + {displacement};"));
    Ok(())
}

pub(crate) fn emit_unlk(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let register = src(insn)?.reg;
    if register == 7 {
        ctx.emit("c->a[7] = rd32(c->a[7]);");
        return Ok(());
    }
    let frame = materialize_expression(ctx, &format!("c->a[{register}]"), "frame");
    ctx.emit(format!("c->a[7] = {frame};"));
    ctx.emit(format!("c->a[{register}] = rd32({frame});"));
    ctx.emit(format!("c->a[7] = {frame} + 4u;"));
    Ok(())
}

pub(crate) fn emit_swap(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let target = operand_register(dst(insn)?);
    let value = materialize_expression(ctx, &target, "value");
    let result = materialize_expression(ctx, &format!("({value} << 16) | ({value} >> 16)"), "res");
    ctx.emit(format!("{target} = {result};"));
    set_nz(ctx, &result, Size::Long, false);
    set_vc_clear(ctx);
    Ok(())
}

pub(crate) fn emit_ext(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let size = size(insn)?;
    let target = operand_register(dst(insn)?);
    let value = materialize_expression(ctx, &target, "value");
    let (expression, result_size) = match size {
        Size::Word => (
            format!(
                "({value} & 0xFFFF0000u) | ((uint32_t)(int32_t)(int8_t)({value}) & 0x0000FFFFu)"
            ),
            Size::Word,
        ),
        Size::Byte | Size::Long => (format!("(uint32_t)(int32_t)(int16_t)({value})"), Size::Long),
    };
    let result = materialize_expression(ctx, &expression, "res");
    ctx.emit(format!("{target} = {result};"));
    set_nz(ctx, &result, result_size, false);
    set_vc_clear(ctx);
    Ok(())
}

pub(crate) fn emit_exg(
    ctx: &mut Ctx<'_>,
    _flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let source = operand_register(src(insn)?);
    let destination = operand_register(dst(insn)?);
    let temporary = materialize_expression(ctx, &source, "tmp");
    ctx.emit(format!("{source} = {destination};"));
    ctx.emit(format!("{destination} = {temporary};"));
    Ok(())
}

pub(crate) fn emit_tas(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
) -> Result<(), EmitError> {
    let destination = Operand::new(dst(insn)?, Size::Byte);
    let (address, load) = ea_read_modify(ctx, flow, destination)?;
    let value = materialize_expression(ctx, &load, "value");
    ctx.emit(format!("c->n = (uint8_t)(({value} >> 7) & 1);"));
    ctx.emit(format!("c->z = (uint8_t)(({value} & 0xFFu) == 0);"));
    set_vc_clear(ctx);
    ea_write(
        ctx,
        flow,
        destination,
        &format!("({value} | 0x80u)"),
        address.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_register_numbers_data_then_address_registers() {
        assert_eq!(combined_register(3), "c->d[3]");
        assert_eq!(combined_register(15), "c->a[7]");
    }

    #[test]
    fn operand_register_follows_the_mode() {
        assert_eq!(operand_register(&EA::with_reg(Mode::Areg, 2)), "c->a[2]");
        assert_eq!(operand_register(&EA::with_reg(Mode::Dreg, 6)), "c->d[6]");
    }

    #[test]
    fn offset_address_scales_by_the_size() {
        assert_eq!(offset_address("base0", 0, Size::Long), "base0");
        assert_eq!(offset_address("base0", 3, Size::Long), "(base0 + 12u)");
        assert_eq!(offset_address("base0", 3, Size::Word), "(base0 + 6u)");
    }
}

#[cfg(test)]
mod emitter_tests {
    use crate::families::test_support::emitted;

    #[test]
    fn emit_movem() {
        let words = [0x4890, 0xFFFF];
        let expected = [
            "{",
            "  c->pending += (64) * 7;",
            "  uint32_t base0 = c->a[0];",
            "  wr16(base0, (uint16_t)(c->d[0]));",
            "  wr16((base0 + 2u), (uint16_t)(c->d[1]));",
            "  wr16((base0 + 4u), (uint16_t)(c->d[2]));",
            "  wr16((base0 + 6u), (uint16_t)(c->d[3]));",
            "  wr16((base0 + 8u), (uint16_t)(c->d[4]));",
            "  wr16((base0 + 10u), (uint16_t)(c->d[5]));",
            "  wr16((base0 + 12u), (uint16_t)(c->d[6]));",
            "  wr16((base0 + 14u), (uint16_t)(c->d[7]));",
            "  wr16((base0 + 16u), (uint16_t)(c->a[0]));",
            "  wr16((base0 + 18u), (uint16_t)(c->a[1]));",
            "  wr16((base0 + 20u), (uint16_t)(c->a[2]));",
            "  wr16((base0 + 22u), (uint16_t)(c->a[3]));",
            "  wr16((base0 + 24u), (uint16_t)(c->a[4]));",
            "  wr16((base0 + 26u), (uint16_t)(c->a[5]));",
            "  wr16((base0 + 28u), (uint16_t)(c->a[6]));",
            "  wr16((base0 + 30u), (uint16_t)(c->a[7]));",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_movep() {
        let words = [0x0108, 0x0004];
        let expected = [
            "{",
            "  uint32_t addr0 = (c->a[0] + 0x00000004u);",
            "  uint32_t value1 = ((uint32_t)rd8(addr0) << 8) | (uint32_t)rd8((addr0 + 2u));",
            "  c->d[0] = (c->d[0] & 0xFFFF0000u) | value1;",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_swap() {
        let words = [0x4840];
        let expected = [
            "{",
            "  uint32_t value0 = c->d[0];",
            "  uint32_t res1 = (value0 << 16) | (value0 >> 16);",
            "  c->d[0] = res1;",
            "  c->n = (uint8_t)(((uint32_t)(res1) >> 31) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res1) & 0xFFFFFFFFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_ext() {
        let words = [0x4880];
        let expected = [
            "{",
            "  uint32_t value0 = c->d[0];",
            "  uint32_t res1 = (value0 & 0xFFFF0000u) | ((uint32_t)(int32_t)(int8_t)(value0) & 0x0000FFFFu);",
            "  c->d[0] = res1;",
            "  c->n = (uint8_t)(((uint32_t)(res1) >> 15) & 1);",
            "  c->z = (uint8_t)((((uint32_t)(res1) & 0x0000FFFFu) == 0));",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_link() {
        let words = [0x4E50, 0x0008];
        let expected = [
            "{",
            "  uint32_t frame0 = c->a[0];",
            "  c->a[7] -= 4;",
            "  wr32(c->a[7], frame0);",
            "  c->a[0] = c->a[7];",
            "  c->a[7] = c->a[7] + 0x00000008u;",
            "  c->pc = 0x00001004u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_unlk() {
        let words = [0x4E58];
        let expected = [
            "{",
            "  uint32_t frame0 = c->a[0];",
            "  c->a[7] = frame0;",
            "  c->a[0] = rd32(frame0);",
            "  c->a[7] = frame0 + 4u;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_exg() {
        let words = [0xC140];
        let expected = [
            "{",
            "  uint32_t tmp0 = c->d[0];",
            "  c->d[0] = c->d[0];",
            "  c->d[0] = tmp0;",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }

    #[test]
    fn emit_tas() {
        let words = [0x4AC0];
        let expected = [
            "{",
            "  uint32_t value0 = (c->d[0] & 0x000000FFu);",
            "  c->n = (uint8_t)((value0 >> 7) & 1);",
            "  c->z = (uint8_t)((value0 & 0xFFu) == 0);",
            "  c->v = 0;",
            "  c->c = 0;",
            "  c->d[0] = (c->d[0] & 0xFFFFFF00u) | (((value0 | 0x80u)) & 0x000000FFu);",
            "  c->pc = 0x00001002u;",
            "}",
        ];
        assert_eq!(emitted(&words), expected);
    }
}
