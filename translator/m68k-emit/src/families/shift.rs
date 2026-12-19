use m68k_core::{Insn, Mode};

use crate::emit::{
    Ctx, EmitError, Flow, dst, ea_read_modify, ea_write, mask_literal, mask_result, materialize,
    materialize_expression, set_nz, src as source_operand, u32_literal,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Asl,
    Asr,
    Lsl,
    Lsr,
    Rol,
    Ror,
    Roxl,
    Roxr,
}

fn bits_of(size: u8) -> u32 {
    u32::from(size) * 8
}

fn top_bits(size: u8, count: u32) -> u64 {
    let bits = bits_of(size);
    let all = (1u64 << bits) - 1;
    if count >= bits {
        return all;
    }
    all ^ ((1u64 << (bits - count)) - 1)
}

fn top_bits_expression(size: u8, count: &str) -> String {
    let bits = bits_of(size);
    format!(
        "({} ^ ((1u << ({bits} - {count})) - 1u))",
        mask_literal(size)
    )
}

fn nested(
    ctx: &mut Ctx<'_>,
    body: impl FnOnce(&mut Ctx<'_>) -> Result<(), EmitError>,
) -> Result<(), EmitError> {
    let start = ctx.lines.len();
    body(ctx)?;
    for line in &mut ctx.lines[start..] {
        line.insert_str(0, "  ");
    }
    Ok(())
}

fn set_cx(ctx: &mut Ctx<'_>, expression: &str) {
    ctx.emit(format!("c->x = c->c = (uint8_t)({expression});"));
}

fn set_c(ctx: &mut Ctx<'_>, expression: &str) {
    ctx.emit(format!("c->c = (uint8_t)({expression});"));
}

fn clear_v(ctx: &mut Ctx<'_>) {
    ctx.emit("c->v = 0;");
}

fn zero_count(ctx: &mut Ctx<'_>, kind: Kind, size: u8, src: &str) {
    if matches!(kind, Kind::Roxl | Kind::Roxr) {
        ctx.emit("c->c = c->x;");
    } else {
        ctx.emit("c->c = 0;");
    }
    clear_v(ctx);
    set_nz(ctx, src, size, false);
}

fn wide_rotate(ctx: &mut Ctx<'_>, left: bool, size: u8, count: u32, src: &str) -> String {
    let bits = bits_of(size);
    let wide_mask = (1u64 << (bits + 1)) - 1;
    let x = materialize_expression(ctx, "c->x", "x");
    let wide = ctx.new_local("wide");
    ctx.emit(format!(
        "uint64_t {wide} = (uint64_t){src} | ((uint64_t){x} << {bits});"
    ));
    let result = ctx.new_local("wide_res");
    let rotated = if left {
        format!("({wide} << {count}) | ({wide} >> ({bits} + 1 - ({count})))")
    } else {
        format!("({wide} >> {count}) | ({wide} << ({bits} + 1 - ({count})))")
    };
    ctx.emit(format!(
        "uint64_t {result} = ({rotated}) & 0x{wide_mask:X}ull;"
    ));
    ctx.emit(format!(
        "c->x = c->c = (uint8_t)(({result} >> {bits}) & 1u);"
    ));
    clear_v(ctx);
    let res = mask_result(ctx, &format!("(uint32_t){result}"), size, "res");
    set_nz(ctx, &res, size, false);
    res
}

fn operation(ctx: &mut Ctx<'_>, kind: Kind, size: u8, count: u32, src: &str) -> String {
    let bits = bits_of(size);
    let sign = u32_literal(1i64 << (bits - 1));
    let res = match kind {
        Kind::Asl => {
            let res = mask_result(ctx, &format!("{src} << {count}"), size, "res");
            set_cx(
                ctx,
                &format!("({src} >> {}) & 1u", i64::from(bits) - i64::from(count)),
            );
            let top = u32_literal(top_bits(size, count + 1) as i64);
            if count >= bits {
                ctx.emit(format!("c->v = (uint8_t)(({src} & {top}) != 0);"));
            } else {
                ctx.emit(format!(
                    "c->v = (uint8_t)(({src} & {top}) != 0 && ({src} & {top}) != {top});"
                ));
            }
            res
        }
        Kind::Asr => {
            let fill = u32_literal(top_bits(size, count) as i64);
            let res = mask_result(
                ctx,
                &format!("({src} >> {count}) | (({src} & {sign}) ? {fill} : 0u)"),
                size,
                "res",
            );
            set_cx(ctx, &format!("({src} >> {}) & 1u", i64::from(count) - 1));
            clear_v(ctx);
            res
        }
        Kind::Lsr => {
            let res = mask_result(ctx, &format!("{src} >> {count}"), size, "res");
            set_cx(ctx, &format!("({src} >> {}) & 1u", i64::from(count) - 1));
            clear_v(ctx);
            res
        }
        Kind::Lsl => {
            let res = mask_result(ctx, &format!("{src} << {count}"), size, "res");
            set_cx(
                ctx,
                &format!("({src} >> {}) & 1u", i64::from(bits) - i64::from(count)),
            );
            clear_v(ctx);
            res
        }
        Kind::Rol | Kind::Ror => {
            let shift = count % bits;
            let res = if shift == 0 {
                src.to_string()
            } else if kind == Kind::Rol {
                mask_result(
                    ctx,
                    &format!("({src} << {shift}) | ({src} >> {})", bits - shift),
                    size,
                    "res",
                )
            } else {
                mask_result(
                    ctx,
                    &format!("({src} >> {shift}) | ({src} << {})", bits - shift),
                    size,
                    "res",
                )
            };
            if kind == Kind::Rol {
                set_c(
                    ctx,
                    &format!("({src} >> {}) & 1u", i64::from(bits) - i64::from(count)),
                );
            } else {
                set_c(ctx, &format!("({src} >> {}) & 1u", i64::from(count) - 1));
            }
            clear_v(ctx);
            res
        }
        Kind::Roxl => return wide_rotate(ctx, true, size, count, src),
        Kind::Roxr => return wide_rotate(ctx, false, size, count, src),
    };
    set_nz(ctx, &res, size, false);
    res
}

fn immediate(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    kind: Kind,
    count: u32,
) -> Result<(), EmitError> {
    let size = insn.size;
    let destination = dst(insn)?;
    ctx.add_cycles(flow, 2 * i64::from(count));
    let src = materialize(ctx, flow, destination, size, None, "src")?;
    let res = operation(ctx, kind, size, count, &src);
    ea_write(ctx, flow, destination, size, &res, None)
}

fn memory(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    kind: Kind,
) -> Result<(), EmitError> {
    let destination = dst(insn)?;
    let (addr, load) = ea_read_modify(ctx, flow, destination, 2)?;
    let src = materialize_expression(ctx, &load, "src");
    let res = operation(ctx, kind, 2, 1, &src);
    ea_write(ctx, flow, destination, 2, &res, addr)
}

fn register(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    kind: Kind,
) -> Result<(), EmitError> {
    let size = insn.size;
    let bits = bits_of(size);
    let count = materialize(ctx, flow, source_operand(insn)?, 4, None, "count")?;
    ctx.emit(format!("{count} &= 0x3Fu;"));
    ctx.add_cycles(flow, format!("2 * {count}"));
    let condition = format!("{count} != 0");
    flow.refresh_skip(ctx, format!("14 * {count}").into(), Some(&condition));
    let src = materialize(ctx, flow, dst(insn)?, size, None, "src")?;

    let flow: &dyn Flow = flow;
    ctx.emit(format!("if ({count} == 0) {{"));
    nested(ctx, |ctx| {
        zero_count(ctx, kind, size, &src);
        Ok(())
    })?;

    match kind {
        Kind::Asl | Kind::Asr | Kind::Lsr | Kind::Lsl => {
            let comparison = if matches!(kind, Kind::Asl | Kind::Asr) {
                "<"
            } else {
                "<="
            };
            ctx.emit(format!("}} else if ({count} {comparison} {bits}) {{"));
            nested(ctx, |ctx| {
                register_small(ctx, flow, kind, size, &count, &src)
            })?;
            ctx.emit("} else {");
            nested(ctx, |ctx| {
                register_large(ctx, flow, kind, size, &count, &src)
            })?;
        }
        _ => {
            ctx.emit("} else {");
            nested(ctx, |ctx| {
                register_rotate(ctx, flow, kind, size, &count, &src)
            })?;
        }
    }
    ctx.emit("}");
    Ok(())
}

fn register_small(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    kind: Kind,
    size: u8,
    count: &str,
    src: &str,
) -> Result<(), EmitError> {
    let bits = bits_of(size);
    let mask = mask_literal(size);
    let sign = u32_literal(1i64 << (bits - 1));
    let res = match kind {
        Kind::Asl => {
            let res = mask_result(ctx, &format!("{src} << {count}"), size, "res");
            set_cx(ctx, &format!("({src} >> ({bits} - {count})) & 1u"));
            let top = top_bits_expression(size, &format!("({count} + 1)"));
            ctx.emit(format!(
                "c->v = (uint8_t)(({src} & {top}) != 0 && ({src} & {top}) != {top});"
            ));
            res
        }
        Kind::Asr => {
            let fill = top_bits_expression(size, count);
            let res = mask_result(
                ctx,
                &format!("({src} >> {count}) | (({src} & {sign}) ? {fill} : 0u)"),
                size,
                "res",
            );
            set_cx(ctx, &format!("({src} >> ({count} - 1)) & 1u"));
            clear_v(ctx);
            res
        }
        Kind::Lsr => {
            let res = mask_result(
                ctx,
                &format!("(uint32_t)((uint64_t){src} >> {count})"),
                size,
                "res",
            );
            set_cx(ctx, &format!("({src} >> ({count} - 1)) & 1u"));
            clear_v(ctx);
            res
        }
        Kind::Lsl => {
            let res = mask_result(
                ctx,
                &format!("(uint32_t)(((uint64_t){src} << {count}) & {mask})"),
                size,
                "res",
            );
            set_cx(ctx, &format!("({src} >> ({bits} - {count})) & 1u"));
            clear_v(ctx);
            res
        }
        Kind::Rol | Kind::Ror | Kind::Roxl | Kind::Roxr => {
            unreachable!("register_small handles only asl, asr, lsl and lsr")
        }
    };
    set_nz(ctx, &res, size, false);
    ea_write(ctx, flow, dst(ctx.insn)?, size, &res, None)
}

fn register_large(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    kind: Kind,
    size: u8,
    count: &str,
    src: &str,
) -> Result<(), EmitError> {
    let mask = mask_literal(size);
    let bits = bits_of(size);
    let sign = u32_literal(1i64 << (bits - 1));
    let res = match kind {
        Kind::Asl => {
            let res = mask_result(ctx, "0u", size, "res");
            set_cx(ctx, &format!("(({count} == {bits}) ? ({src} & 1u) : 0u)"));
            ctx.emit(format!("c->v = (uint8_t)(({src} != 0));"));
            res
        }
        Kind::Asr => {
            let res = mask_result(ctx, &format!("({src} & {sign}) ? {mask} : 0u"), size, "res");
            set_cx(ctx, &format!("({src} >> {}) & 1u", bits - 1));
            clear_v(ctx);
            res
        }
        _ => {
            let res = mask_result(ctx, "0u", size, "res");
            set_cx(ctx, "0u");
            clear_v(ctx);
            res
        }
    };
    set_nz(ctx, &res, size, false);
    ea_write(ctx, flow, dst(ctx.insn)?, size, &res, None)
}

fn register_rotate(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    kind: Kind,
    size: u8,
    count: &str,
    src: &str,
) -> Result<(), EmitError> {
    let bits = bits_of(size);
    let mask = mask_literal(size);
    let shift = ctx.new_local("shift");
    let res = ctx.new_local("res");
    if matches!(kind, Kind::Rol | Kind::Ror) {
        ctx.emit(format!("uint32_t {shift} = {count} % {bits};"));
        ctx.emit(format!("uint32_t {res} = {src};"));
        ctx.emit(format!("if ({shift} != 0) {{"));
        let rotated = if kind == Kind::Rol {
            format!("({src} << {shift}) | ({src} >> ({bits} - {shift}))")
        } else {
            format!("({src} >> {shift}) | ({src} << ({bits} - {shift}))")
        };
        ctx.emit(format!("  {res} = ({rotated}) & {mask};"));
        ctx.emit("}");
        if kind == Kind::Rol {
            set_c(
                ctx,
                &format!("({src} >> (({bits} - {shift}) % {bits})) & 1u"),
            );
        } else {
            set_c(ctx, &format!("({src} >> (({count} - 1) % {bits})) & 1u"));
        }
        clear_v(ctx);
        set_nz(ctx, &res, size, false);
        return ea_write(ctx, flow, dst(ctx.insn)?, size, &res, None);
    }

    let left = kind == Kind::Roxl;
    let wide_mask = (1u64 << (bits + 1)) - 1;
    let x = materialize_expression(ctx, "c->x", "x");
    let wide = ctx.new_local("wide");
    ctx.emit(format!(
        "uint64_t {wide} = (uint64_t){src} | ((uint64_t){x} << {bits});"
    ));
    ctx.emit(format!("uint32_t {shift} = {count} % {};", bits + 1));
    ctx.emit(format!("uint64_t {res} = {wide};"));
    ctx.emit(format!("if ({shift} != 0) {{"));
    let rotated = if left {
        format!("({wide} << {shift}) | ({wide} >> ({bits} + 1 - {shift}))")
    } else {
        format!("({wide} >> {shift}) | ({wide} << ({bits} + 1 - {shift}))")
    };
    ctx.emit(format!("  {res} = ({rotated}) & 0x{wide_mask:X}ull;"));
    ctx.emit("}");
    ctx.emit(format!("c->x = c->c = (uint8_t)(({res} >> {bits}) & 1u);"));
    clear_v(ctx);
    let value = mask_result(ctx, &format!("(uint32_t){res}"), size, "res");
    set_nz(ctx, &value, size, false);
    ea_write(ctx, flow, dst(ctx.insn)?, size, &value, None)
}

fn dispatch(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    kind: Kind,
) -> Result<(), EmitError> {
    match &insn.src {
        None => memory(ctx, flow, insn, kind),
        Some(source) if source.mode == Mode::Imm => immediate(ctx, flow, insn, kind, source.value),
        Some(_) => register(ctx, flow, insn, kind),
    }
}

pub fn emit_asl(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    dispatch(ctx, flow, insn, Kind::Asl)
}

pub fn emit_asr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    dispatch(ctx, flow, insn, Kind::Asr)
}

pub fn emit_lsl(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    dispatch(ctx, flow, insn, Kind::Lsl)
}

pub fn emit_lsr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    dispatch(ctx, flow, insn, Kind::Lsr)
}

pub fn emit_rol(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    dispatch(ctx, flow, insn, Kind::Rol)
}

pub fn emit_ror(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    dispatch(ctx, flow, insn, Kind::Ror)
}

pub fn emit_roxl(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    dispatch(ctx, flow, insn, Kind::Roxl)
}

pub fn emit_roxr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    dispatch(ctx, flow, insn, Kind::Roxr)
}
