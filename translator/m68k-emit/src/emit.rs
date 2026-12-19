use std::fmt;

use m68k_core::{EA, Insn, Mode, Op};

use crate::families;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported(pub String);

impl fmt::Display for Unsupported {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmitError {
    Unsupported(Unsupported),
    Malformed(String),
}

impl EmitError {
    pub fn unsupported(message: impl Into<String>) -> EmitError {
        EmitError::Unsupported(Unsupported(message.into()))
    }

    pub fn kind(&self) -> &'static str {
        match self {
            EmitError::Unsupported(_) => "Unsupported",
            EmitError::Malformed(_) => "Malformed",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            EmitError::Unsupported(Unsupported(message)) | EmitError::Malformed(message) => message,
        }
    }
}

impl fmt::Display for EmitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message())
    }
}

impl From<Unsupported> for EmitError {
    fn from(error: Unsupported) -> EmitError {
        EmitError::Unsupported(error)
    }
}

/// A Python value that the emitters pass as either an int or a C expression;
/// flows may tell the two apart, as `ProgramFlow.after_sr_write` does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CValue {
    Int(i64),
    Expr(String),
}

impl fmt::Display for CValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CValue::Int(value) => write!(formatter, "{value}"),
            CValue::Expr(text) => formatter.write_str(text),
        }
    }
}

impl From<i64> for CValue {
    fn from(value: i64) -> CValue {
        CValue::Int(value)
    }
}

impl From<String> for CValue {
    fn from(text: String) -> CValue {
        CValue::Expr(text)
    }
}

impl From<&str> for CValue {
    fn from(text: &str) -> CValue {
        CValue::Expr(text.to_string())
    }
}

pub fn size_mask(size: u8) -> u64 {
    (1u64 << (u32::from(size) * 8)) - 1
}

pub fn mask_literal(size: u8) -> String {
    format!("0x{:08X}u", size_mask(size))
}

pub fn u32_literal(value: i64) -> String {
    format!("0x{:08X}u", value & 0xFFFF_FFFF)
}

fn constant(value: u32, size: u8) -> String {
    format!(
        "0x{:0width$X}u",
        u64::from(value) & size_mask(size),
        width = usize::from(size) * 2
    )
}

pub fn py_hex(value: i64, width: usize) -> String {
    if value < 0 {
        format!(
            "-{:0width$X}",
            value.unsigned_abs(),
            width = width.saturating_sub(1)
        )
    } else {
        format!("{value:0width$X}")
    }
}

pub struct Ctx<'a> {
    pub insn: &'a Insn,
    pub lines: Vec<String>,
    next_local: u32,
}

impl<'a> Ctx<'a> {
    pub fn for_insn(insn: &'a Insn) -> Ctx<'a> {
        Ctx {
            insn,
            lines: Vec::new(),
            next_local: 0,
        }
    }

    pub fn emit(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
    }

    pub fn new_local(&mut self, hint: &str) -> String {
        let name = format!("{hint}{}", self.next_local);
        self.next_local += 1;
        name
    }

    pub fn add_cycles(&mut self, flow: &mut dyn Flow, amount: impl Into<CValue>) {
        flow.add_extra_cycles(self, amount.into());
    }
}

pub trait Flow {
    fn add_extra_cycles(&mut self, ctx: &mut Ctx<'_>, amount: CValue) {
        ctx.emit(format!("c->pending += ({amount}) * 7;"));
    }

    fn pc_relative(&self, value: i64) -> i64 {
        value
    }

    fn after_sr_write(&mut self, _ctx: &mut Ctx<'_>, _next_pc: CValue) {}

    fn refresh_skip(&mut self, _ctx: &mut Ctx<'_>, _busy_mclk: CValue, _condition: Option<&str>) {}

    fn goto(&mut self, ctx: &mut Ctx<'_>, target: i64);

    fn branch_if(&mut self, ctx: &mut Ctx<'_>, cond_c_expr: &str, target: i64);

    fn call(&mut self, ctx: &mut Ctx<'_>, target: i64, return_addr: i64);

    fn call_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str, return_addr: i64);

    fn jump_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str);

    fn ret(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str);

    fn trap(&mut self, ctx: &mut Ctx<'_>, reason: &str);

    fn fallthrough(&mut self, ctx: &mut Ctx<'_>);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TestFlow;

impl Flow for TestFlow {
    fn goto(&mut self, ctx: &mut Ctx<'_>, target: i64) {
        ctx.emit(format!("c->pc = {};", u32_literal(target)));
        ctx.emit("return;");
    }

    fn branch_if(&mut self, ctx: &mut Ctx<'_>, cond_c_expr: &str, target: i64) {
        ctx.emit(format!("if ({cond_c_expr}) {{"));
        ctx.emit(format!("  c->pc = {};", u32_literal(target)));
        ctx.emit("  return;");
        ctx.emit("}");
    }

    fn call(&mut self, ctx: &mut Ctx<'_>, target: i64, return_addr: i64) {
        ctx.emit("c->a[7] -= 4;");
        ctx.emit(format!("wr32(c->a[7], {});", u32_literal(return_addr)));
        ctx.emit(format!("c->pc = {};", u32_literal(target)));
        ctx.emit("return;");
    }

    fn call_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str, return_addr: i64) {
        let target = ctx.new_local("target");
        ctx.emit(format!("uint32_t {target} = {addr_c_expr};"));
        ctx.emit("c->a[7] -= 4;");
        ctx.emit(format!("wr32(c->a[7], {});", u32_literal(return_addr)));
        ctx.emit(format!("c->pc = {target};"));
        ctx.emit("return;");
    }

    fn jump_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str) {
        ctx.emit(format!("c->pc = {addr_c_expr};"));
        ctx.emit("return;");
    }

    fn ret(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str) {
        ctx.emit(format!("c->pc = {addr_c_expr};"));
        ctx.emit("return;");
    }

    fn trap(&mut self, ctx: &mut Ctx<'_>, reason: &str) {
        let addr = py_hex(ctx.insn.addr, 6);
        ctx.emit(format!("m68k_trap(c, 0x{addr}u, \"{reason}\");"));
    }

    fn fallthrough(&mut self, ctx: &mut Ctx<'_>) {
        let next_addr = ctx.insn.addr + i64::from(ctx.insn.length);
        ctx.emit(format!("c->pc = {};", u32_literal(next_addr)));
    }
}

pub fn is_supported_op(name: &str) -> bool {
    Op::from_name(name).is_some_and(|op| families::emitter(op).is_some())
}

pub fn supported(insn: &Insn) -> bool {
    families::emitter(insn.op).is_some()
}

pub fn emit_insn(insn: &Insn, flow: &mut dyn Flow) -> Result<Vec<String>, EmitError> {
    let Some(emitter) = families::emitter(insn.op) else {
        return Err(EmitError::unsupported(format!(
            "no emitter for '{}'",
            insn.op.name()
        )));
    };
    let mut ctx = Ctx::for_insn(insn);
    emitter(&mut ctx, flow, insn)?;
    if insn.flow == m68k_core::Flow::Next {
        flow.fallthrough(&mut ctx);
    }
    let mut lines = Vec::with_capacity(ctx.lines.len() + 2);
    lines.push("{".to_string());
    lines.extend(ctx.lines.into_iter().map(|line| format!("  {line}")));
    lines.push("}".to_string());
    Ok(lines)
}

pub fn src(insn: &Insn) -> Result<&EA, EmitError> {
    insn.src
        .as_ref()
        .ok_or_else(|| EmitError::Malformed(format!("{} has no source operand", insn.op.name())))
}

pub fn dst(insn: &Insn) -> Result<&EA, EmitError> {
    insn.dst.as_ref().ok_or_else(|| {
        EmitError::Malformed(format!("{} has no destination operand", insn.op.name()))
    })
}

pub fn target(insn: &Insn) -> Result<i64, EmitError> {
    insn.target
        .ok_or_else(|| EmitError::Malformed(format!("{} has no target", insn.op.name())))
}

pub fn cond(insn: &Insn) -> Result<u8, EmitError> {
    insn.cond
        .ok_or_else(|| EmitError::Malformed(format!("{} has no condition", insn.op.name())))
}

fn index_term(ea: &EA) -> String {
    let register = if ea.xareg { "a" } else { "d" };
    let base = format!("c->{register}[{}]", ea.xreg);
    if ea.xlong {
        return base;
    }
    format!("(uint32_t)(int32_t)(int16_t)({base} & 0xFFFFu)")
}

fn step_of(ea: &EA, size: u8) -> u8 {
    if size == 1 && ea.reg == 7 { 2 } else { size }
}

pub fn ea_addr(ctx: &mut Ctx<'_>, flow: &dyn Flow, ea: &EA, size: u8) -> Result<String, EmitError> {
    let reg = ea.reg;
    Ok(match ea.mode {
        Mode::Ind => format!("c->a[{reg}]"),
        Mode::Postinc => {
            let address = ctx.new_local("ea");
            let step = step_of(ea, size);
            ctx.emit(format!("uint32_t {address} = c->a[{reg}];"));
            ctx.emit(format!("c->a[{reg}] += {step}u;"));
            address
        }
        Mode::Predec => {
            let step = step_of(ea, size);
            ctx.emit(format!("c->a[{reg}] -= {step}u;"));
            format!("c->a[{reg}]")
        }
        Mode::Disp => format!("(c->a[{reg}] + {})", u32_literal(i64::from(ea.disp))),
        Mode::Index => format!(
            "(c->a[{reg}] + {} + {})",
            u32_literal(i64::from(ea.disp)),
            index_term(ea)
        ),
        Mode::Pcdisp => u32_literal(flow.pc_relative(i64::from(ea.value))),
        Mode::Pcindex => format!(
            "({} + {})",
            u32_literal(flow.pc_relative(i64::from(ea.value))),
            index_term(ea)
        ),
        Mode::Absw | Mode::Absl => u32_literal(i64::from(ea.value)),
        Mode::Dreg | Mode::Areg | Mode::Imm => {
            return Err(EmitError::unsupported(format!(
                "no address for mode '{}'",
                ea.mode.name()
            )));
        }
    })
}

pub fn ea_read(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    ea: &EA,
    size: u8,
    addr: Option<String>,
) -> Result<String, EmitError> {
    let reg = ea.reg;
    match ea.mode {
        Mode::Dreg if size == 4 => return Ok(format!("c->d[{reg}]")),
        Mode::Dreg => return Ok(format!("(c->d[{reg}] & {})", mask_literal(size))),
        Mode::Areg if size == 4 => return Ok(format!("c->a[{reg}]")),
        Mode::Areg => return Ok(format!("(c->a[{reg}] & {})", mask_literal(size))),
        Mode::Imm => return Ok(constant(ea.value, size)),
        _ => {}
    }
    let addr = match addr {
        Some(addr) => addr,
        None => ea_addr(ctx, flow, ea, size)?,
    };
    Ok(format!("rd{}({addr})", u32::from(size) * 8))
}

pub fn ea_write(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    ea: &EA,
    size: u8,
    value: &str,
    addr: Option<String>,
) -> Result<(), EmitError> {
    let reg = ea.reg;
    match ea.mode {
        Mode::Dreg => {
            if size == 4 {
                ctx.emit(format!("c->d[{reg}] = {value};"));
            } else {
                let keep = 0xFFFF_FFFF ^ size_mask(size);
                ctx.emit(format!(
                    "c->d[{reg}] = (c->d[{reg}] & 0x{keep:08X}u) | (({value}) & {});",
                    mask_literal(size)
                ));
            }
            return Ok(());
        }
        Mode::Areg => {
            if size == 4 {
                ctx.emit(format!("c->a[{reg}] = {value};"));
            } else {
                ctx.emit(format!(
                    "c->a[{reg}] = (uint32_t)(int32_t)(int16_t)({value});"
                ));
            }
            return Ok(());
        }
        Mode::Imm => return Err(EmitError::unsupported("write to an immediate operand")),
        _ => {}
    }
    let addr = match addr {
        Some(addr) => addr,
        None => ea_addr(ctx, flow, ea, size)?,
    };
    ctx.emit(format!("wr{}({addr}, {value});", u32::from(size) * 8));
    Ok(())
}

/// The 68000 reaches the bus with the low word first, at the higher address.
/// wr32 writes the high word first, which swaps the two bus cycles and is
/// visible to hardware registers even though the final memory is identical.
/// The value is materialized so both writes see the same source and the
/// source read still happens before the destination address is computed.
pub fn write_predecrement_long(ctx: &mut Ctx<'_>, addr: &str, value: &str) {
    let stored = materialize_expression(ctx, value, "stored");
    ctx.emit(format!("wr16(({addr}) + 2u, (uint16_t)({stored}));"));
    ctx.emit(format!("wr16({addr}, (uint16_t)({stored} >> 16));"));
}

fn is_register_or_immediate(ea: &EA) -> bool {
    matches!(ea.mode, Mode::Dreg | Mode::Areg | Mode::Imm)
}

pub fn ea_preload_addr(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    ea: &EA,
    size: u8,
) -> Result<Option<String>, EmitError> {
    if is_register_or_immediate(ea) {
        return Ok(None);
    }
    ea_addr(ctx, flow, ea, size).map(Some)
}

pub fn ea_read_modify(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    ea: &EA,
    size: u8,
) -> Result<(Option<String>, String), EmitError> {
    if is_register_or_immediate(ea) {
        return Ok((None, ea_read(ctx, flow, ea, size, None)?));
    }
    let addr = ea_addr(ctx, flow, ea, size)?;
    let load = ea_read(ctx, flow, ea, size, Some(addr.clone()))?;
    Ok((Some(addr), load))
}

pub fn materialize(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    ea: &EA,
    size: u8,
    addr: Option<String>,
    hint: &str,
) -> Result<String, EmitError> {
    let name = ctx.new_local(hint);
    let value = ea_read(ctx, flow, ea, size, addr)?;
    ctx.emit(format!("uint32_t {name} = {value};"));
    Ok(name)
}

pub fn materialize_expression(ctx: &mut Ctx<'_>, expression: &str, hint: &str) -> String {
    let name = ctx.new_local(hint);
    ctx.emit(format!("uint32_t {name} = {expression};"));
    name
}

pub fn sign_extend_word(ctx: &mut Ctx<'_>, value: &str, hint: &str) -> String {
    let name = ctx.new_local(hint);
    ctx.emit(format!(
        "uint32_t {name} = (uint32_t)(int32_t)(int16_t)({value});"
    ));
    name
}

pub fn mask_result(ctx: &mut Ctx<'_>, expression: &str, size: u8, hint: &str) -> String {
    let name = ctx.new_local(hint);
    ctx.emit(format!(
        "uint32_t {name} = (uint32_t)({expression}) & {};",
        mask_literal(size)
    ));
    name
}

const CONDITIONS: [&str; 16] = [
    "1",
    "0",
    "(!c->c && !c->z)",
    "(c->c || c->z)",
    "!c->c",
    "c->c",
    "!c->z",
    "c->z",
    "!c->v",
    "c->v",
    "!c->n",
    "c->n",
    "!(c->n ^ c->v)",
    "(c->n ^ c->v)",
    "(!c->z && !(c->n ^ c->v))",
    "(c->z || (c->n ^ c->v))",
];

pub fn cond_expr(cond: u8) -> &'static str {
    CONDITIONS[usize::from(cond)]
}

pub fn set_nz(ctx: &mut Ctx<'_>, value: &str, size: u8, accumulate: bool) {
    let bits = u32::from(size) * 8;
    let mask = mask_literal(size);
    ctx.emit(format!(
        "c->n = (uint8_t)(((uint32_t)({value}) >> {}) & 1);",
        bits - 1
    ));
    let zero = format!("(((uint32_t)({value}) & {mask}) == 0)");
    if accumulate {
        ctx.emit(format!("c->z = (uint8_t)(c->z && {zero});"));
    } else {
        ctx.emit(format!("c->z = (uint8_t)({zero});"));
    }
}

pub fn set_vc_clear(ctx: &mut Ctx<'_>) {
    ctx.emit("c->v = 0;");
    ctx.emit("c->c = 0;");
}

pub fn set_logic_flags(ctx: &mut Ctx<'_>, value: &str, size: u8) {
    set_nz(ctx, value, size, false);
    set_vc_clear(ctx);
}

fn extend_term(extend: Option<&str>) -> String {
    extend.map_or_else(String::new, |extend| format!(" + (uint64_t)({extend})"))
}

pub fn flag_add(
    ctx: &mut Ctx<'_>,
    src: &str,
    dst: &str,
    result: &str,
    size: u8,
    extend: Option<&str>,
    accumulate: bool,
) {
    let bits = u32::from(size) * 8;
    let mask = mask_literal(size);
    let extra = extend_term(extend);
    ctx.emit(format!(
        "c->x = c->c = (uint8_t)(((uint64_t)({src}) + (uint64_t)({dst}){extra}) > {mask});"
    ));
    ctx.emit(format!(
        "c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({result})) & \
         ((uint32_t)({dst}) ^ (uint32_t)({result}))) >> {}) & 1));",
        bits - 1
    ));
    set_nz(ctx, result, size, accumulate);
}

pub fn flag_sub(
    ctx: &mut Ctx<'_>,
    src: &str,
    dst: &str,
    result: &str,
    size: u8,
    extend: Option<&str>,
    accumulate: bool,
) {
    let bits = u32::from(size) * 8;
    let extra = extend_term(extend);
    ctx.emit(format!(
        "c->x = c->c = (uint8_t)((uint64_t)({dst}) < ((uint64_t)({src}){extra}));"
    ));
    ctx.emit(format!(
        "c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({dst})) & \
         ((uint32_t)({result}) ^ (uint32_t)({dst}))) >> {}) & 1));",
        bits - 1
    ));
    set_nz(ctx, result, size, accumulate);
}

pub fn flag_cmp(ctx: &mut Ctx<'_>, src: &str, dst: &str, result: &str, size: u8) {
    let bits = u32::from(size) * 8;
    ctx.emit(format!(
        "c->c = (uint8_t)((uint64_t)({dst}) < (uint64_t)({src}));"
    ));
    ctx.emit(format!(
        "c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({dst})) & \
         ((uint32_t)({result}) ^ (uint32_t)({dst}))) >> {}) & 1));",
        bits - 1
    ));
    set_nz(ctx, result, size, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use m68k_core::decode;

    fn emitted(words: &[u16]) -> Vec<String> {
        let mut buffer = vec![0u8; 0x1000 + 16];
        for (index, word) in words.iter().enumerate() {
            buffer[0x1000 + 2 * index..0x1002 + 2 * index].copy_from_slice(&word.to_be_bytes());
        }
        emit_insn(&decode(&buffer, 0x1000), &mut TestFlow).expect("emits")
    }

    #[test]
    fn moveq_sets_flags_and_falls_through() {
        assert_eq!(
            emitted(&[0x76FF]),
            [
                "{",
                "  uint32_t src0 = 0xFFFFFFFFu;",
                "  c->d[3] = src0;",
                "  c->n = (uint8_t)(((uint32_t)(src0) >> 31) & 1);",
                "  c->z = (uint8_t)((((uint32_t)(src0) & 0xFFFFFFFFu) == 0));",
                "  c->v = 0;",
                "  c->c = 0;",
                "  c->pc = 0x00001002u;",
                "}",
            ]
        );
    }

    #[test]
    fn dbf_counts_cycles_before_branching() {
        assert_eq!(
            emitted(&[0x51C8, 0xFFFC]),
            [
                "{",
                "  uint32_t count0 = (uint16_t)(c->d[0] - 1u);",
                "  if (!(0)) {",
                "    c->d[0] = (c->d[0] & 0xFFFF0000u) | count0;",
                "  }",
                "  c->pending += ((0) ? 0 : ((count0 != 0xFFFFu) ? -2 : 2)) * 7;",
                "  if (!(0) && (count0 != 0xFFFFu)) {",
                "    c->pc = 0x00000FFEu;",
                "    return;",
                "  }",
                "  c->pc = 0x00001004u;",
                "}",
            ]
        );
    }

    #[test]
    fn divu_numbers_temporaries_in_allocation_order() {
        let lines = emitted(&[0x80FC, 0x0000]);
        assert_eq!(lines[3], "  m68k_trap(c, 0x001000u, \"division by zero\");");
        assert_eq!(lines[5], "    uint32_t dividend3 = c->d[0];");
        assert_eq!(lines[7], "    c->pending += (divide_cycles4) * 7;");
        assert_eq!(lines[8], "    uint32_t quotient1 = dividend3 / src0;");
    }

    #[test]
    fn address_of_a_register_is_unsupported() {
        let insn = Insn::new(0, 2, Op::Nop);
        let mut ctx = Ctx::for_insn(&insn);
        let error = ea_addr(&mut ctx, &TestFlow, &EA::with_reg(Mode::Dreg, 1), 4).unwrap_err();
        assert_eq!(error.kind(), "Unsupported");
        assert_eq!(error.message(), "no address for mode 'dreg'");
    }

    #[test]
    fn every_decoder_op_has_an_emitter() {
        assert!(Op::ALL.iter().all(|op| is_supported_op(op.name())));
        assert!(!is_supported_op("no_such_op"));
    }

    #[test]
    fn python_formatting_helpers() {
        assert_eq!(py_hex(-5, 6), "-00005");
        assert_eq!(py_hex(0x1000, 6), "001000");
        assert_eq!(u32_literal(-1), "0xFFFFFFFFu");
        assert_eq!(CValue::Int(-2).to_string(), "-2");
        assert_eq!(mask_literal(1), "0x000000FFu");
    }
}
