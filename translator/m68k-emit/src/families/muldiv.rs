use m68k_core::Insn;

use crate::emit::{Ctx, EmitError, Flow, dst, materialize, set_nz, set_vc_clear, src};

fn popcount(ctx: &mut Ctx<'_>, expression: &str, hint: &str) -> String {
    let total = ctx.new_local(hint);
    ctx.emit(format!("uint32_t {total} = {expression};"));
    ctx.emit(format!(
        "{total} = {total} - (({total} >> 1) & 0x55555555u);"
    ));
    ctx.emit(format!(
        "{total} = ({total} & 0x33333333u) + (({total} >> 2) & 0x33333333u);"
    ));
    ctx.emit(format!(
        "{total} = ({total} + ({total} >> 4)) & 0x0F0F0F0Fu;"
    ));
    ctx.emit(format!("{total} = ({total} * 0x01010101u) >> 24;"));
    total
}

fn multiply(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    signed: bool,
) -> Result<(), EmitError> {
    let source = materialize(ctx, flow, src(insn)?, 2, None, "src")?;
    let multiplier = if signed {
        let multiplier = ctx.new_local("multiplier");
        ctx.emit(format!(
            "uint32_t {multiplier} = (uint32_t)(int32_t)(int16_t){source};"
        ));
        ctx.add_cycles(flow, format!("m68k_muls_extra_cycles((uint16_t){source})"));
        multiplier
    } else {
        let cycles = popcount(ctx, &source, "cycles");
        ctx.add_cycles(flow, format!("2 * {cycles}"));
        source
    };
    let register = dst(insn)?.reg;
    let destination = ctx.new_local("dst");
    if signed {
        ctx.emit(format!(
            "uint32_t {destination} = (uint32_t)(int32_t)(int16_t)(c->d[{register}] & 0xFFFFu);"
        ));
    } else {
        ctx.emit(format!(
            "uint32_t {destination} = c->d[{register}] & 0xFFFFu;"
        ));
    }
    let result = ctx.new_local("res");
    ctx.emit(format!("uint32_t {result} = {multiplier} * {destination};"));
    ctx.emit(format!("c->d[{register}] = {result};"));
    set_nz(ctx, &result, 4, false);
    set_vc_clear(ctx);
    Ok(())
}

fn indented(ctx: &mut Ctx<'_>, pad: &str, emit: impl FnOnce(&mut Ctx<'_>)) {
    let start = ctx.lines.len();
    emit(ctx);
    for line in &mut ctx.lines[start..] {
        line.insert_str(0, pad);
    }
}

fn indented_div_flags(ctx: &mut Ctx<'_>, value: &str, pad: &str) {
    indented(ctx, pad, |ctx| {
        set_nz(ctx, value, 2, false);
        set_vc_clear(ctx);
    });
}

fn refresh_skip(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, divide_cycles: &str, pad: &str) {
    indented(ctx, pad, |ctx| {
        flow.refresh_skip(ctx, format!("7 * {divide_cycles}").into(), None)
    });
}

fn divide(
    ctx: &mut Ctx<'_>,
    flow: &mut dyn Flow,
    insn: &Insn,
    signed: bool,
) -> Result<(), EmitError> {
    let source = materialize(ctx, flow, src(insn)?, 2, None, "src")?;
    let register = dst(insn)?.reg;
    let quotient = ctx.new_local("quotient");
    let remainder = ctx.new_local("remainder");
    ctx.emit(format!("if ({source} == 0) {{"));
    flow.trap(ctx, "division by zero");
    ctx.emit("} else {");
    let dividend = ctx.new_local("dividend");
    ctx.emit(format!("  uint32_t {dividend} = c->d[{register}];"));
    let divide_cycles = ctx.new_local("divide_cycles");
    let helper = if signed {
        "m68k_divs_cycles"
    } else {
        "m68k_divu_cycles"
    };
    ctx.emit(format!(
        "  unsigned {divide_cycles} = {helper}({dividend}, (uint16_t){source});"
    ));
    indented(ctx, "  ", |ctx| {
        ctx.add_cycles(flow, divide_cycles.as_str())
    });
    if signed {
        let special = ctx.new_local("special");
        ctx.emit(format!(
            "  uint32_t {special} = ({dividend} == 0x80000000u) && ({source} == 0xFFFFu);"
        ));
        let value = ctx.new_local("value");
        let divisor = ctx.new_local("divisor");
        ctx.emit(format!(
            "  int32_t {value} = {special} ? 0 : (int32_t){dividend};"
        ));
        ctx.emit(format!(
            "  int32_t {divisor} = {special} ? 1 : (int32_t)(int16_t){source};"
        ));
        ctx.emit(format!("  int32_t {quotient} = {value} / {divisor};"));
        ctx.emit(format!("  int32_t {remainder} = {value} % {divisor};"));
        ctx.emit(format!("  if ({special}) {{"));
        ctx.emit(format!("    c->d[{register}] = 0;"));
        ctx.emit("    c->n = 0;");
        ctx.emit("    c->z = 1;");
        ctx.emit("    c->v = 0;");
        ctx.emit("    c->c = 0;");
        ctx.emit(format!(
            "  }} else if ({quotient} < -32768 || {quotient} > 32767) {{"
        ));
        ctx.emit("    c->v = 1;");
        ctx.emit("  } else {");
        ctx.emit(format!(
            "    c->d[{register}] = (uint32_t)(uint16_t){quotient} | ((uint32_t){remainder} << 16);"
        ));
        indented_div_flags(ctx, &quotient, "    ");
        ctx.emit("  }");
        refresh_skip(ctx, flow, &divide_cycles, "  ");
    } else {
        ctx.emit(format!("  uint32_t {quotient} = {dividend} / {source};"));
        ctx.emit(format!("  uint32_t {remainder} = {dividend} % {source};"));
        ctx.emit(format!("  if ({quotient} > 0xFFFFu) {{"));
        ctx.emit("    c->v = 1;");
        ctx.emit("  } else {");
        ctx.emit(format!(
            "    c->d[{register}] = {quotient} | ({remainder} << 16);"
        ));
        indented_div_flags(ctx, &quotient, "    ");
        refresh_skip(ctx, flow, &divide_cycles, "    ");
        ctx.emit("  }");
    }
    ctx.emit("}");
    Ok(())
}

pub fn emit_mulu(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    multiply(ctx, flow, insn, false)
}

pub fn emit_muls(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    multiply(ctx, flow, insn, true)
}

pub fn emit_divu(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    divide(ctx, flow, insn, false)
}

pub fn emit_divs(ctx: &mut Ctx<'_>, flow: &mut dyn Flow, insn: &Insn) -> Result<(), EmitError> {
    divide(ctx, flow, insn, true)
}
