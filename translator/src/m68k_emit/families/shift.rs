use crate::m68k_core::{Insn, Mode};

use crate::m68k_emit::emit::{
    CValue, Ctx, Flow, Operand, Size, dst, ea_read_modify, ea_write, mask_literal, mask_result,
    materialize, materialize_expression, set_nz, size, src, u32_literal,
};
use crate::text::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShiftKind {
    Asl,
    Asr,
    Lsl,
    Lsr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RotateKind {
    Rol,
    Ror,
    Roxl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Shift(ShiftKind),
    Rotate(RotateKind),
}

impl Kind {
    fn through_extend(self) -> bool {
        matches!(self, Kind::Rotate(RotateKind::Roxl))
    }
}

fn top_bits(size: Size, count: u32) -> u64 {
    let bits = size.bits();
    if count >= bits {
        return size.mask();
    }
    size.mask() ^ ((1u64 << (bits - count)) - 1)
}

fn top_bits_expression(size: Size, count: &str) -> String {
    format!(
        "({} ^ ((1u << ({} - {count})) - 1u))",
        mask_literal(size),
        size.bits()
    )
}

fn sign_literal(size: Size) -> String {
    u32_literal(1i64 << (size.bits() - 1))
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

fn zero_count(ctx: &mut Ctx<'_>, kind: Kind, size: Size, src: &str) {
    if kind.through_extend() {
        ctx.emit("c->c = c->x;");
    } else {
        ctx.emit("c->c = 0;");
    }
    clear_v(ctx);
    set_nz(ctx, src, size, false);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shift<'a, K> {
    kind: K,
    size: Size,
    count: u32,
    src: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RegisterShift<'a, K> {
    kind: K,
    size: Size,
    count: &'a str,
    src: &'a str,
}

fn wide_rotate(ctx: &mut Ctx<'_>, left: bool, shift: Shift<'_, RotateKind>) -> String {
    let Shift {
        size, count, src, ..
    } = shift;
    let bits = size.bits();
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

fn shift_operation(ctx: &mut Ctx<'_>, shift: Shift<'_, ShiftKind>) -> String {
    let Shift {
        kind,
        size,
        count,
        src,
    } = shift;
    let bits = size.bits();
    let out_of_top = i64::from(bits) - i64::from(count);
    let below = i64::from(count) - 1;
    let res = match kind {
        ShiftKind::Asl => {
            let res = mask_result(ctx, &format!("{src} << {count}"), size, "res");
            set_cx(ctx, &format!("({src} >> {out_of_top}) & 1u"));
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
        ShiftKind::Asr => {
            let fill = u32_literal(top_bits(size, count) as i64);
            let sign = sign_literal(size);
            let res = mask_result(
                ctx,
                &format!("({src} >> {count}) | (({src} & {sign}) ? {fill} : 0u)"),
                size,
                "res",
            );
            set_cx(ctx, &format!("({src} >> {below}) & 1u"));
            clear_v(ctx);
            res
        }
        ShiftKind::Lsr => {
            let res = mask_result(ctx, &format!("{src} >> {count}"), size, "res");
            set_cx(ctx, &format!("({src} >> {below}) & 1u"));
            clear_v(ctx);
            res
        }
        ShiftKind::Lsl => {
            let res = mask_result(ctx, &format!("{src} << {count}"), size, "res");
            set_cx(ctx, &format!("({src} >> {out_of_top}) & 1u"));
            clear_v(ctx);
            res
        }
    };
    set_nz(ctx, &res, size, false);
    res
}

fn rotate_operation(ctx: &mut Ctx<'_>, shift: Shift<'_, RotateKind>) -> String {
    let Shift {
        kind,
        size,
        count,
        src,
    } = shift;
    let bits = size.bits();
    let left = match kind {
        RotateKind::Roxl => return wide_rotate(ctx, true, shift),
        RotateKind::Rol => true,
        RotateKind::Ror => false,
    };
    let amount = count % bits;
    let res = if amount == 0 {
        src.to_string()
    } else if left {
        let expression = format!("({src} << {amount}) | ({src} >> {})", bits - amount);
        mask_result(ctx, &expression, size, "res")
    } else {
        let expression = format!("({src} >> {amount}) | ({src} << {})", bits - amount);
        mask_result(ctx, &expression, size, "res")
    };
    let carry_bit = if left {
        i64::from(bits) - i64::from(count)
    } else {
        i64::from(count) - 1
    };
    set_c(ctx, &format!("({src} >> {carry_bit}) & 1u"));
    clear_v(ctx);
    set_nz(ctx, &res, size, false);
    res
}

fn operation(ctx: &mut Ctx<'_>, kind: Kind, size: Size, count: u32, src: &str) -> String {
    match kind {
        Kind::Shift(kind) => shift_operation(
            ctx,
            Shift {
                kind,
                size,
                count,
                src,
            },
        ),
        Kind::Rotate(kind) => rotate_operation(
            ctx,
            Shift {
                kind,
                size,
                count,
                src,
            },
        ),
    }
}

fn immediate(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    kind: Kind,
    count: u32,
) -> Result<(), Error> {
    let size = size(insn)?;
    let destination = Operand::new(dst(insn)?, size);
    ctx.add_cycles(flow, 2 * i64::from(count));
    let source = materialize(ctx, flow, destination, None, "src")?;
    let res = operation(ctx, kind, size, count, &source);
    ea_write(ctx, flow, destination, &res, None)
}

fn memory(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn, kind: Kind) -> Result<(), Error> {
    let destination = Operand::new(dst(insn)?, Size::Word);
    let (addr, load) = ea_read_modify(ctx, flow, destination)?;
    let source = materialize_expression(ctx, &load, "src");
    let res = operation(ctx, kind, Size::Word, 1, &source);
    ea_write(ctx, flow, destination, &res, addr.as_deref())
}

fn nested(
    ctx: &mut Ctx<'_>,
    body: impl FnOnce(&mut Ctx<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    ctx.indented("  ", body)
}

fn register(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn, kind: Kind) -> Result<(), Error> {
    let size = size(insn)?;
    let bits = size.bits();
    let destination = Operand::new(dst(insn)?, size);
    let count = materialize(
        ctx,
        flow,
        Operand::new(src(insn)?, Size::Long),
        None,
        "count",
    )?;
    ctx.emit(format!("{count} &= 0x3Fu;"));
    ctx.add_cycles(flow, format!("2 * {count}"));
    let condition = format!("{count} != 0");
    flow.refresh_skip(ctx, CValue::Expr(format!("14 * {count}")), Some(&condition));
    let source = materialize(ctx, flow, destination, None, "src")?;
    let flow: &dyn Flow = flow;

    ctx.emit(format!("if ({count} == 0) {{"));
    nested(ctx, |ctx| {
        zero_count(ctx, kind, size, &source);
        Ok(())
    })?;
    match kind {
        Kind::Shift(kind) => {
            let comparison = match kind {
                ShiftKind::Asl | ShiftKind::Asr => "<",
                ShiftKind::Lsl | ShiftKind::Lsr => "<=",
            };
            let shift = RegisterShift {
                kind,
                size,
                count: &count,
                src: &source,
            };
            ctx.emit(format!("}} else if ({count} {comparison} {bits}) {{"));
            nested(ctx, |ctx| register_small(ctx, flow, destination, shift))?;
            ctx.emit("} else {");
            nested(ctx, |ctx| register_large(ctx, flow, destination, shift))?;
        }
        Kind::Rotate(kind) => {
            let shift = RegisterShift {
                kind,
                size,
                count: &count,
                src: &source,
            };
            ctx.emit("} else {");
            nested(ctx, |ctx| register_rotate(ctx, flow, destination, shift))?;
        }
    }
    ctx.emit("}");
    Ok(())
}

fn register_small(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    destination: Operand<'_>,
    shift: RegisterShift<'_, ShiftKind>,
) -> Result<(), Error> {
    let RegisterShift {
        kind,
        size,
        count,
        src,
    } = shift;
    let bits = size.bits();
    let res = match kind {
        ShiftKind::Asl => {
            let res = mask_result(ctx, &format!("{src} << {count}"), size, "res");
            set_cx(ctx, &format!("({src} >> ({bits} - {count})) & 1u"));
            let top = top_bits_expression(size, &format!("({count} + 1)"));
            ctx.emit(format!(
                "c->v = (uint8_t)(({src} & {top}) != 0 && ({src} & {top}) != {top});"
            ));
            res
        }
        ShiftKind::Asr => {
            let fill = top_bits_expression(size, count);
            let sign = sign_literal(size);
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
        ShiftKind::Lsr => {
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
        ShiftKind::Lsl => {
            let mask = mask_literal(size);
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
    };
    set_nz(ctx, &res, size, false);
    ea_write(ctx, flow, destination, &res, None)
}

fn register_large(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    destination: Operand<'_>,
    shift: RegisterShift<'_, ShiftKind>,
) -> Result<(), Error> {
    let RegisterShift {
        kind,
        size,
        count,
        src,
    } = shift;
    let bits = size.bits();
    let res = match kind {
        ShiftKind::Asl => {
            let res = mask_result(ctx, "0u", size, "res");
            set_cx(ctx, &format!("(({count} == {bits}) ? ({src} & 1u) : 0u)"));
            ctx.emit(format!("c->v = (uint8_t)(({src} != 0));"));
            res
        }
        ShiftKind::Asr => {
            let expression = format!(
                "({src} & {}) ? {} : 0u",
                sign_literal(size),
                mask_literal(size)
            );
            let res = mask_result(ctx, &expression, size, "res");
            set_cx(ctx, &format!("({src} >> {}) & 1u", bits - 1));
            clear_v(ctx);
            res
        }
        ShiftKind::Lsl | ShiftKind::Lsr => {
            let res = mask_result(ctx, "0u", size, "res");
            set_cx(ctx, "0u");
            clear_v(ctx);
            res
        }
    };
    set_nz(ctx, &res, size, false);
    ea_write(ctx, flow, destination, &res, None)
}

fn register_rotate(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    destination: Operand<'_>,
    shift: RegisterShift<'_, RotateKind>,
) -> Result<(), Error> {
    let RegisterShift {
        kind,
        size,
        count,
        src,
    } = shift;
    let bits = size.bits();
    let amount = ctx.new_local("shift");
    let res = ctx.new_local("res");
    let left = match kind {
        RotateKind::Rol => true,
        RotateKind::Ror => false,
        RotateKind::Roxl => {
            return register_rotate_extend(ctx, flow, destination, shift, (&amount, &res));
        }
    };
    ctx.emit(format!("uint32_t {amount} = {count} % {bits};"));
    ctx.emit(format!("uint32_t {res} = {src};"));
    ctx.emit(format!("if ({amount} != 0) {{"));
    let rotated = if left {
        format!("({src} << {amount}) | ({src} >> ({bits} - {amount}))")
    } else {
        format!("({src} >> {amount}) | ({src} << ({bits} - {amount}))")
    };
    ctx.emit(format!("  {res} = ({rotated}) & {};", mask_literal(size)));
    ctx.emit("}");
    if left {
        set_c(
            ctx,
            &format!("({src} >> (({bits} - {amount}) % {bits})) & 1u"),
        );
    } else {
        set_c(ctx, &format!("({src} >> (({count} - 1) % {bits})) & 1u"));
    }
    clear_v(ctx);
    set_nz(ctx, &res, size, false);
    ea_write(ctx, flow, destination, &res, None)
}

fn register_rotate_extend(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    destination: Operand<'_>,
    shift: RegisterShift<'_, RotateKind>,
    (amount, res): (&str, &str),
) -> Result<(), Error> {
    let RegisterShift {
        kind,
        size,
        count,
        src,
    } = shift;
    let bits = size.bits();
    let wide_mask = (1u64 << (bits + 1)) - 1;
    let x = materialize_expression(ctx, "c->x", "x");
    let wide = ctx.new_local("wide");
    ctx.emit(format!(
        "uint64_t {wide} = (uint64_t){src} | ((uint64_t){x} << {bits});"
    ));
    ctx.emit(format!("uint32_t {amount} = {count} % {};", bits + 1));
    ctx.emit(format!("uint64_t {res} = {wide};"));
    ctx.emit(format!("if ({amount} != 0) {{"));
    let rotated = if kind == RotateKind::Roxl {
        format!("({wide} << {amount}) | ({wide} >> ({bits} + 1 - {amount}))")
    } else {
        format!("({wide} >> {amount}) | ({wide} << ({bits} + 1 - {amount}))")
    };
    ctx.emit(format!("  {res} = ({rotated}) & 0x{wide_mask:X}ull;"));
    ctx.emit("}");
    ctx.emit(format!("c->x = c->c = (uint8_t)(({res} >> {bits}) & 1u);"));
    clear_v(ctx);
    let value = mask_result(ctx, &format!("(uint32_t){res}"), size, "res");
    set_nz(ctx, &value, size, false);
    ea_write(ctx, flow, destination, &value, None)
}

fn dispatch(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn, kind: Kind) -> Result<(), Error> {
    match &insn.src {
        None => memory(ctx, flow, insn, kind),
        Some(source) if source.mode == Mode::Imm => immediate(ctx, flow, insn, kind, source.value),
        Some(_) => register(ctx, flow, insn, kind),
    }
}

pub(crate) fn emit_asl(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    dispatch(ctx, flow, insn, Kind::Shift(ShiftKind::Asl))
}

pub(crate) fn emit_asr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    dispatch(ctx, flow, insn, Kind::Shift(ShiftKind::Asr))
}

pub(crate) fn emit_lsl(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    dispatch(ctx, flow, insn, Kind::Shift(ShiftKind::Lsl))
}

pub(crate) fn emit_lsr(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    dispatch(ctx, flow, insn, Kind::Shift(ShiftKind::Lsr))
}

pub(crate) fn emit_rol(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    dispatch(ctx, flow, insn, Kind::Rotate(RotateKind::Rol))
}

pub(crate) fn emit_ror(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    dispatch(ctx, flow, insn, Kind::Rotate(RotateKind::Ror))
}

pub(crate) fn emit_roxl(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), Error> {
    dispatch(ctx, flow, insn, Kind::Rotate(RotateKind::Roxl))
}
