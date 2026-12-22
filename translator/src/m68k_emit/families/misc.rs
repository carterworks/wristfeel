use crate::m68k_core::{EA, Insn, Mode};

use crate::m68k_emit::emit::{
    Ctx, Field, Flow, Operand, Size, dst, ea_addr, extra, materialize_expression, set_nz,
    set_vc_clear, size, src, write_predecrement_long,
};
use crate::text::Error;

fn combined_register(index: u8) -> String {
    if index < 8 {
        format!("c->d[{index}]")
    } else {
        format!("c->a[{}]", index - 8)
    }
}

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
) -> Result<(), Error> {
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
) -> Result<(), Error> {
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

fn to_mem(insn: &Insn) -> Result<bool, Error> {
    extra(insn, Field::ToMem, |extra| extra.to_mem)
}

pub(crate) fn emit_movem(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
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

pub(crate) fn emit_swap(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let target = operand_register(dst(insn)?);
    let value = materialize_expression(ctx, &target, "value");
    let result = materialize_expression(ctx, &format!("({value} << 16) | ({value} >> 16)"), "res");
    ctx.emit(format!("{target} = {result};"));
    set_nz(ctx, &result, Size::Long, false);
    set_vc_clear(ctx);
    Ok(())
}

pub(crate) fn emit_ext(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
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

pub(crate) fn emit_exg(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    let source = operand_register(src(insn)?);
    let destination = operand_register(dst(insn)?);
    let temporary = materialize_expression(ctx, &source, "tmp");
    ctx.emit(format!("{source} = {destination};"));
    ctx.emit(format!("{destination} = {temporary};"));
    Ok(())
}
