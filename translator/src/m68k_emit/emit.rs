use std::fmt;

use crate::m68k_core::{EA, Insn, Mode};
use crate::text::Error;

use crate::m68k_emit::families;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Size {
    Byte,
    Word,
    Long,
}

impl Size {
    pub fn from_bytes(bytes: u8) -> Option<Size> {
        match bytes {
            1 => Some(Size::Byte),
            2 => Some(Size::Word),
            4 => Some(Size::Long),
            _ => None,
        }
    }

    pub fn bytes(self) -> u8 {
        match self {
            Size::Byte => 1,
            Size::Word => 2,
            Size::Long => 4,
        }
    }

    pub fn bits(self) -> u32 {
        u32::from(self.bytes()) * 8
    }

    pub fn mask(self) -> u64 {
        (1u64 << self.bits()) - 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Source,
    Destination,
    Target,
    Condition,
    Size,
    ToMem,
    Regs,
    Vector,
}

impl fmt::Display for Field {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Field::Source => "source operand",
            Field::Destination => "destination operand",
            Field::Target => "target",
            Field::Condition => "condition",
            Field::Size => "operand size",
            Field::ToMem => "to_mem",
            Field::Regs => "regs",
            Field::Vector => "vector",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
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

pub fn mask_literal(size: Size) -> String {
    format!("0x{:08X}u", size.mask())
}

pub fn u32_literal(value: i64) -> String {
    format!("0x{:08X}u", value & 0xFFFF_FFFF)
}

fn constant(value: u32, size: Size) -> String {
    format!(
        "0x{:0width$X}u",
        u64::from(value) & size.mask(),
        width = usize::from(size.bytes()) * 2
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ctx<'a> {
    insn: &'a Insn,
    lines: Vec<String>,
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

    pub fn insn(&self) -> &'a Insn {
        self.insn
    }

    pub fn into_lines(self) -> Vec<String> {
        self.lines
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

    pub(crate) fn indent_since(&mut self, start: usize, pad: &str) {
        for line in &mut self.lines[start..] {
            line.insert_str(0, pad);
        }
    }

    pub(crate) fn indented<T>(&mut self, pad: &str, body: impl FnOnce(&mut Self) -> T) -> T {
        let start = self.lines.len();
        let result = body(self);
        self.indent_since(start, pad);
        result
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

pub fn emit_insn(insn: &Insn, flow: &mut dyn Flow) -> Result<Vec<String>, Error> {
    let emitter = families::emitter(insn.op).ok_or_else(|| {
        Error::new(format!(
            "{:06X}: no emitter for {}",
            insn.addr,
            insn.op.name()
        ))
    })?;
    let mut ctx = Ctx::for_insn(insn);
    emitter(&mut ctx, flow, insn)?;
    if insn.flow == crate::m68k_core::Flow::Next {
        flow.fallthrough(&mut ctx);
    }
    let body = ctx.into_lines();
    let mut lines = Vec::with_capacity(body.len() + 2);
    lines.push("{".to_string());
    lines.extend(body.into_iter().map(|line| format!("  {line}")));
    lines.push("}".to_string());
    Ok(lines)
}

fn malformed(insn: &Insn, field: Field) -> Error {
    Error::new(format!("{} has no {field}", insn.op.name()))
}

pub fn src(insn: &Insn) -> Result<&EA, Error> {
    insn.src
        .as_ref()
        .ok_or_else(|| malformed(insn, Field::Source))
}

pub fn dst(insn: &Insn) -> Result<&EA, Error> {
    insn.dst
        .as_ref()
        .ok_or_else(|| malformed(insn, Field::Destination))
}

pub fn target(insn: &Insn) -> Result<i64, Error> {
    insn.target.ok_or_else(|| malformed(insn, Field::Target))
}

pub fn condition(insn: &Insn) -> Result<&'static str, Error> {
    insn.cond
        .and_then(cond_expr)
        .ok_or_else(|| malformed(insn, Field::Condition))
}

pub fn size(insn: &Insn) -> Result<Size, Error> {
    Size::from_bytes(insn.size).ok_or_else(|| malformed(insn, Field::Size))
}

pub(crate) fn extra<'i, T>(
    insn: &'i Insn,
    field: Field,
    get: impl FnOnce(&'i crate::m68k_core::Extra) -> Option<T>,
) -> Result<T, Error> {
    get(&insn.extra).ok_or_else(|| malformed(insn, field))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operand<'e> {
    ea: &'e EA,
    size: Size,
}

impl<'e> Operand<'e> {
    pub fn new(ea: &'e EA, size: Size) -> Operand<'e> {
        Operand { ea, size }
    }

    pub fn ea(self) -> &'e EA {
        self.ea
    }

    pub fn size(self) -> Size {
        self.size
    }

    fn is_register_or_immediate(self) -> bool {
        match self.ea.mode {
            Mode::Dreg | Mode::Areg | Mode::Imm => true,
            Mode::Ind
            | Mode::Postinc
            | Mode::Predec
            | Mode::Disp
            | Mode::Index
            | Mode::Absw
            | Mode::Absl
            | Mode::Pcdisp
            | Mode::Pcindex => false,
        }
    }

    fn address_step(self) -> u8 {
        if self.size == Size::Byte && self.ea.reg == 7 {
            2
        } else {
            self.size.bytes()
        }
    }
}

fn index_term(ea: &EA) -> String {
    let register = if ea.xareg { "a" } else { "d" };
    let base = format!("c->{register}[{}]", ea.xreg);
    if ea.xlong {
        return base;
    }
    format!("(uint32_t)(int32_t)(int16_t)({base} & 0xFFFFu)")
}

pub fn ea_addr(ctx: &mut Ctx<'_>, flow: &dyn Flow, operand: Operand<'_>) -> Result<String, Error> {
    let ea = operand.ea();
    let reg = ea.reg;
    Ok(match ea.mode {
        Mode::Ind => format!("c->a[{reg}]"),
        Mode::Postinc => {
            let address = ctx.new_local("ea");
            ctx.emit(format!("uint32_t {address} = c->a[{reg}];"));
            ctx.emit(format!("c->a[{reg}] += {}u;", operand.address_step()));
            address
        }
        Mode::Predec => {
            ctx.emit(format!("c->a[{reg}] -= {}u;", operand.address_step()));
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
            return Err(Error::new(format!(
                "no address for mode {}",
                ea.mode.name()
            )));
        }
    })
}

pub fn ea_read(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
    addr: Option<&str>,
) -> Result<String, Error> {
    let Operand { ea, size } = operand;
    let reg = ea.reg;
    let long = size == Size::Long;
    match ea.mode {
        Mode::Dreg if long => return Ok(format!("c->d[{reg}]")),
        Mode::Dreg => return Ok(format!("(c->d[{reg}] & {})", mask_literal(size))),
        Mode::Areg if long => return Ok(format!("c->a[{reg}]")),
        Mode::Areg => return Ok(format!("(c->a[{reg}] & {})", mask_literal(size))),
        Mode::Imm => return Ok(constant(ea.value, size)),
        Mode::Ind
        | Mode::Postinc
        | Mode::Predec
        | Mode::Disp
        | Mode::Index
        | Mode::Absw
        | Mode::Absl
        | Mode::Pcdisp
        | Mode::Pcindex => {}
    }
    let addr = match addr {
        Some(addr) => addr.to_string(),
        None => ea_addr(ctx, flow, operand)?,
    };
    Ok(format!("rd{}({addr})", size.bits()))
}

pub fn ea_write(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
    value: &str,
    addr: Option<&str>,
) -> Result<(), Error> {
    let Operand { ea, size } = operand;
    let reg = ea.reg;
    match ea.mode {
        Mode::Dreg => {
            if size == Size::Long {
                ctx.emit(format!("c->d[{reg}] = {value};"));
            } else {
                let keep = 0xFFFF_FFFF ^ size.mask();
                ctx.emit(format!(
                    "c->d[{reg}] = (c->d[{reg}] & 0x{keep:08X}u) | (({value}) & {});",
                    mask_literal(size)
                ));
            }
            return Ok(());
        }
        Mode::Areg => {
            if size == Size::Long {
                ctx.emit(format!("c->a[{reg}] = {value};"));
            } else {
                ctx.emit(format!(
                    "c->a[{reg}] = (uint32_t)(int32_t)(int16_t)({value});"
                ));
            }
            return Ok(());
        }
        Mode::Imm => return Err(Error::new("write to an immediate operand")),
        Mode::Ind
        | Mode::Postinc
        | Mode::Predec
        | Mode::Disp
        | Mode::Index
        | Mode::Absw
        | Mode::Absl
        | Mode::Pcdisp
        | Mode::Pcindex => {}
    }
    let addr = match addr {
        Some(addr) => addr.to_string(),
        None => ea_addr(ctx, flow, operand)?,
    };
    ctx.emit(format!("wr{}({addr}, {value});", size.bits()));
    Ok(())
}

pub fn write_predecrement_long(ctx: &mut Ctx<'_>, addr: &str, value: &str) {
    let stored = materialize_expression(ctx, value, "stored");
    ctx.emit(format!("wr16(({addr}) + 2u, (uint16_t)({stored}));"));
    ctx.emit(format!("wr16({addr}, (uint16_t)({stored} >> 16));"));
}

pub fn ea_preload_addr(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
) -> Result<Option<String>, Error> {
    if operand.is_register_or_immediate() {
        return Ok(None);
    }
    ea_addr(ctx, flow, operand).map(Some)
}

pub fn ea_read_modify(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
) -> Result<(Option<String>, String), Error> {
    if operand.is_register_or_immediate() {
        return Ok((None, ea_read(ctx, flow, operand, None)?));
    }
    let addr = ea_addr(ctx, flow, operand)?;
    let load = ea_read(ctx, flow, operand, Some(&addr))?;
    Ok((Some(addr), load))
}

pub fn materialize(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
    addr: Option<&str>,
    hint: &str,
) -> Result<String, Error> {
    let name = ctx.new_local(hint);
    let value = ea_read(ctx, flow, operand, addr)?;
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

pub fn mask_result(ctx: &mut Ctx<'_>, expression: &str, size: Size, hint: &str) -> String {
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

pub fn cond_expr(cond: u8) -> Option<&'static str> {
    CONDITIONS.get(usize::from(cond)).copied()
}

pub fn set_nz(ctx: &mut Ctx<'_>, value: &str, size: Size, accumulate: bool) {
    let mask = mask_literal(size);
    ctx.emit(format!(
        "c->n = (uint8_t)(((uint32_t)({value}) >> {}) & 1);",
        size.bits() - 1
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

pub fn set_logic_flags(ctx: &mut Ctx<'_>, value: &str, size: Size) {
    set_nz(ctx, value, size, false);
    set_vc_clear(ctx);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagInputs<'a> {
    pub src: &'a str,
    pub dst: &'a str,
    pub result: &'a str,
    pub size: Size,
    pub extend: Option<&'a str>,
    pub accumulate: bool,
}

fn extend_term(extend: Option<&str>) -> String {
    extend.map_or_else(String::new, |extend| format!(" + (uint64_t)({extend})"))
}

pub fn flag_add(ctx: &mut Ctx<'_>, inputs: &FlagInputs<'_>) {
    let FlagInputs {
        src,
        dst,
        result,
        size,
        extend,
        accumulate,
    } = *inputs;
    let mask = mask_literal(size);
    let extra = extend_term(extend);
    ctx.emit(format!(
        "c->x = c->c = (uint8_t)(((uint64_t)({src}) + (uint64_t)({dst}){extra}) > {mask});"
    ));
    ctx.emit(format!(
        "c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({result})) & \
         ((uint32_t)({dst}) ^ (uint32_t)({result}))) >> {}) & 1));",
        size.bits() - 1
    ));
    set_nz(ctx, result, size, accumulate);
}

pub fn flag_sub(ctx: &mut Ctx<'_>, inputs: &FlagInputs<'_>) {
    let FlagInputs {
        src,
        dst,
        result,
        size,
        extend,
        accumulate,
    } = *inputs;
    let extra = extend_term(extend);
    ctx.emit(format!(
        "c->x = c->c = (uint8_t)((uint64_t)({dst}) < ((uint64_t)({src}){extra}));"
    ));
    ctx.emit(format!(
        "c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({dst})) & \
         ((uint32_t)({result}) ^ (uint32_t)({dst}))) >> {}) & 1));",
        size.bits() - 1
    ));
    set_nz(ctx, result, size, accumulate);
}

pub fn flag_cmp(ctx: &mut Ctx<'_>, src: &str, dst: &str, result: &str, size: Size) {
    ctx.emit(format!(
        "c->c = (uint8_t)((uint64_t)({dst}) < (uint64_t)({src}));"
    ));
    ctx.emit(format!(
        "c->v = (uint8_t)((((((uint32_t)({src}) ^ (uint32_t)({dst})) & \
         ((uint32_t)({result}) ^ (uint32_t)({dst}))) >> {}) & 1));",
        size.bits() - 1
    ));
    set_nz(ctx, result, size, false);
}
