use m68k_core::{EA, Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, dst, ea_addr, ea_read_modify, ea_write, materialize,
    materialize_expression, set_nz, set_vc_clear, src, u32_literal, write_predecrement_long,
};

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

fn store_register(ctx: &mut Ctx<'_>, size: u8, address: &str, register: u8) {
    let value = combined_register(register);
    if size == 2 {
        ctx.emit(format!("wr16({address}, (uint16_t)({value}));"));
    } else {
        ctx.emit(format!("wr32({address}, {value});"));
    }
}

fn load_register(ctx: &mut Ctx<'_>, size: u8, address: &str, register: u8) {
    let target = combined_register(register);
    if size == 2 {
        ctx.emit(format!(
            "{target} = (uint32_t)(int32_t)(int16_t)rd16({address});"
        ));
    } else {
        ctx.emit(format!("{target} = rd32({address});"));
    }
}

fn offset_address(base: &str, index: usize, size: u8) -> String {
    if index == 0 {
        base.to_string()
    } else {
        format!("({base} + {}u)", index * usize::from(size))
    }
}

fn movem_store(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    ea: &EA,
    size: u8,
    registers: &[u8],
) -> Result<(), EmitError> {
    let width = usize::from(size);
    if ea.mode == Mode::Predec {
        let base = materialize_expression(ctx, &format!("c->a[{}]", ea.reg), "base");
        for (index, &register) in registers.iter().enumerate() {
            let address = format!("({base} - {}u)", (index + 1) * width);
            if size == 2 {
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
    let expression = ea_addr(ctx, flow, ea, size)?;
    let base = materialize_expression(ctx, &expression, "base");
    for (index, &register) in registers.iter().enumerate() {
        store_register(ctx, size, &offset_address(&base, index, size), register);
    }
    Ok(())
}

fn movem_load(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    ea: &EA,
    size: u8,
    registers: &[u8],
) -> Result<(), EmitError> {
    if ea.mode == Mode::Postinc {
        let base = materialize_expression(ctx, &format!("c->a[{}]", ea.reg), "base");
        for (index, &register) in registers.iter().enumerate() {
            load_register(ctx, size, &offset_address(&base, index, size), register);
        }
        if !registers.is_empty() {
            ctx.emit(format!(
                "c->a[{}] = {base} + {}u;",
                ea.reg,
                registers.len() * usize::from(size)
            ));
        }
        return Ok(());
    }
    let expression = ea_addr(ctx, flow, ea, size)?;
    let base = materialize_expression(ctx, &expression, "base");
    for (index, &register) in registers.iter().enumerate() {
        load_register(ctx, size, &offset_address(&base, index, size), register);
    }
    Ok(())
}

fn to_mem(insn: &Insn) -> Result<bool, EmitError> {
    insn.extra
        .to_mem
        .ok_or_else(|| EmitError::Malformed(format!("{} has no to_mem", insn.op.name())))
}

pub fn emit_movem(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let registers = insn
        .extra
        .regs
        .as_deref()
        .ok_or_else(|| EmitError::Malformed("movem has no regs".to_string()))?;
    let extra = registers.len() as i64 * if size == 4 { 8 } else { 4 };
    if extra != 0 {
        ctx.add_cycles(flow, extra);
    }
    if to_mem(insn)? {
        movem_store(ctx, flow, dst(insn)?, size, registers)?;
    } else {
        movem_load(ctx, flow, src(insn)?, size, registers)?;
    }
    if size == 4 {
        flow.refresh_skip(ctx, (7 * extra).into(), None);
    }
    Ok(())
}

pub fn emit_movep(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let size = insn.size;
    let to_memory = to_mem(insn)?;
    let operand = if to_memory { dst(insn)? } else { src(insn)? };
    let expression = ea_addr(ctx, flow, operand, size)?;
    let address = materialize_expression(ctx, &expression, "addr");
    let count: usize = if size == 2 { 2 } else { 4 };
    let location = |index: usize| {
        if index == 0 {
            address.clone()
        } else {
            format!("({address} + {}u)", index * 2)
        }
    };
    if to_memory {
        let source = materialize(ctx, flow, src(insn)?, 4, None, "src")?;
        for index in 0..count {
            let shift = 8 * (count - 1 - index);
            ctx.emit(format!(
                "wr8({}, (uint8_t)({source} >> {shift}));",
                location(index)
            ));
        }
        return Ok(());
    }
    let terms: Vec<String> = (0..count)
        .map(|index| {
            let shift = 8 * (count - 1 - index);
            let term = format!("(uint32_t)rd8({})", location(index));
            if shift != 0 {
                format!("({term} << {shift})")
            } else {
                term
            }
        })
        .collect();
    let value = materialize_expression(ctx, &terms.join(" | "), "value");
    let target = operand_register(dst(insn)?);
    if size == 2 {
        ctx.emit(format!("{target} = ({target} & 0xFFFF0000u) | {value};"));
    } else {
        ctx.emit(format!("{target} = {value};"));
    }
    Ok(())
}

pub fn emit_link(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let register = src(insn)?.reg;
    let disp = insn
        .extra
        .disp
        .ok_or_else(|| EmitError::Malformed("link has no disp".to_string()))?;
    let displacement = u32_literal(i64::from(disp));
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

pub fn emit_unlk(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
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

pub fn emit_swap(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let target = operand_register(dst(insn)?);
    let value = materialize_expression(ctx, &target, "value");
    let result = materialize_expression(ctx, &format!("({value} << 16) | ({value} >> 16)"), "res");
    ctx.emit(format!("{target} = {result};"));
    set_nz(ctx, &result, 4, false);
    set_vc_clear(ctx);
    Ok(())
}

pub fn emit_ext(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let target = operand_register(dst(insn)?);
    let value = materialize_expression(ctx, &target, "value");
    if insn.size == 2 {
        let result = materialize_expression(
            ctx,
            &format!(
                "({value} & 0xFFFF0000u) | ((uint32_t)(int32_t)(int8_t)({value}) & 0x0000FFFFu)"
            ),
            "res",
        );
        ctx.emit(format!("{target} = {result};"));
        set_nz(ctx, &result, 2, false);
    } else {
        let result = materialize_expression(
            ctx,
            &format!("(uint32_t)(int32_t)(int16_t)({value})"),
            "res",
        );
        ctx.emit(format!("{target} = {result};"));
        set_nz(ctx, &result, 4, false);
    }
    set_vc_clear(ctx);
    Ok(())
}

pub fn emit_exg(ctx: &mut Ctx<'_>, _flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let source = operand_register(src(insn)?);
    let destination = operand_register(dst(insn)?);
    let temporary = materialize_expression(ctx, &source, "tmp");
    ctx.emit(format!("{source} = {destination};"));
    ctx.emit(format!("{destination} = {temporary};"));
    Ok(())
}

pub fn emit_tas(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    let destination = dst(insn)?;
    let (address, load) = ea_read_modify(ctx, flow, destination, 1)?;
    let value = materialize_expression(ctx, &load, "value");
    ctx.emit(format!("c->n = (uint8_t)(({value} >> 7) & 1);"));
    ctx.emit(format!("c->z = (uint8_t)(({value} & 0xFFu) == 0);"));
    set_vc_clear(ctx);
    ea_write(
        ctx,
        flow,
        destination,
        1,
        &format!("({value} | 0x80u)"),
        address,
    )
}
