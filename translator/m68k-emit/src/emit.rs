//! The per-instruction C emitter: `tools/m68k/emit.py`.
//!
//! [`emit_insn`] turns one decoded 68000 instruction into the lines of one C
//! block. Control transfers are delegated to a [`Flow`], which decides what a
//! branch, call or trap becomes; [`TestFlow`] is the one-instruction flow the
//! tests use. The helpers (`ea_*`, `materialize*`, `set_*`, `flag_*`) are the
//! building blocks the instruction families in [`crate::families`] share.

use std::fmt;

use m68k_core::{EA, Insn, Mode, Op};
use thiserror::Error;

use crate::families;

/// The size of an operand access, which the Python code passes as 1, 2 or 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Size {
    /// One byte (`.b`).
    Byte,
    /// Two bytes (`.w`).
    Word,
    /// Four bytes (`.l`).
    Long,
}

impl Size {
    /// Converts a byte count, as `Insn::size` stores it, to a size.
    ///
    /// Returns `None` for anything but 1, 2 or 4 (the decoder gives unsized
    /// instructions size 0).
    pub fn from_bytes(bytes: u8) -> Option<Size> {
        match bytes {
            1 => Some(Size::Byte),
            2 => Some(Size::Word),
            4 => Some(Size::Long),
            _ => None,
        }
    }

    /// Returns the number of bytes: 1, 2 or 4.
    pub fn bytes(self) -> u8 {
        match self {
            Size::Byte => 1,
            Size::Word => 2,
            Size::Long => 4,
        }
    }

    /// Returns the number of bits: 8, 16 or 32.
    pub fn bits(self) -> u32 {
        u32::from(self.bytes()) * 8
    }

    /// Returns the value mask of this size (`size_mask` in Python): 0xFF,
    /// 0xFFFF or 0xFFFFFFFF.
    pub fn mask(self) -> u64 {
        (1u64 << self.bits()) - 1
    }
}

/// An instruction shape the emitter cannot translate (Python `Unsupported`).
///
/// The translator turns these into a run-time trap instead of failing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum Unsupported {
    /// The operand has no memory address: a data or address register, or an
    /// immediate.
    #[error("no address for mode '{}'", .0.name())]
    NoAddress(Mode),
    /// The destination is an immediate operand.
    #[error("write to an immediate operand")]
    WriteToImmediate,
}

/// A part of an instruction that an emitter needs and the instruction lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// `Insn::src`.
    Source,
    /// `Insn::dst`.
    Destination,
    /// `Insn::target`.
    Target,
    /// `Insn::cond`, or a condition code above 15.
    Condition,
    /// `Insn::size` of 1, 2 or 4.
    Size,
    /// `Extra::to_mem`.
    ToMem,
    /// `Extra::regs`.
    Regs,
    /// `Extra::vector`.
    Vector,
    /// `Extra::disp`.
    Disp,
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
            Field::Disp => "disp",
        })
    }
}

/// Why [`emit_insn`] or one of the helpers failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EmitError {
    /// The instruction cannot be translated; Python raises `Unsupported`.
    #[error(transparent)]
    Unsupported(#[from] Unsupported),
    /// The instruction lacks a part its emitter needs. The decoder never
    /// produces such an instruction; Python fails with `AttributeError`,
    /// `KeyError` or `TypeError` there.
    #[error("{} has no {field}", .op.name())]
    Malformed {
        /// The instruction's operation.
        op: Op,
        /// The missing part.
        field: Field,
    },
}

impl EmitError {
    /// Returns the error's kind as the parity check prints it:
    /// `"Unsupported"` or `"Malformed"`.
    pub fn kind(&self) -> &'static str {
        match self {
            EmitError::Unsupported(_) => "Unsupported",
            EmitError::Malformed { .. } => "Malformed",
        }
    }
}

/// A value the Python emitters pass to a [`Flow`] hook as either an int or a
/// C expression string. Flows may tell the two apart, as
/// `ProgramFlow.after_sr_write` does with `isinstance(next_pc, int)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CValue {
    /// A Python int; displayed in decimal.
    Int(i64),
    /// A C expression; displayed as is.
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

/// Formats a mask of `size` as a C literal (`mask_literal` in Python).
///
/// Returns `0x000000FFu`, `0x0000FFFFu` or `0xFFFFFFFFu`.
pub fn mask_literal(size: Size) -> String {
    format!("0x{:08X}u", size.mask())
}

/// Formats the low 32 bits of `value` as a C literal (`_u32` in Python).
///
/// Returns eight upper-case hex digits with a `0x` prefix and a `u` suffix.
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

/// Formats `value` like Python's `format(value, "0{width}X")`.
///
/// Returns upper-case hex zero-padded to `width` characters; a negative value
/// keeps its sign inside the width, as Python does (`-5` at width 6 is
/// `-00005`).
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

/// The emission state of one instruction (Python `Ctx`): the instruction,
/// the C lines emitted so far and the counter that numbers temporaries.
#[derive(Debug, Clone, PartialEq)]
pub struct Ctx<'a> {
    insn: &'a Insn,
    lines: Vec<String>,
    next_local: u32,
}

impl<'a> Ctx<'a> {
    /// Starts an empty context for `insn`.
    pub fn for_insn(insn: &'a Insn) -> Ctx<'a> {
        Ctx {
            insn,
            lines: Vec::new(),
            next_local: 0,
        }
    }

    /// Returns the instruction being emitted.
    pub fn insn(&self) -> &'a Insn {
        self.insn
    }

    /// Returns the lines emitted so far, without the enclosing braces.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Consumes the context and returns its lines.
    pub fn into_lines(self) -> Vec<String> {
        self.lines
    }

    /// Appends one line of C.
    pub fn emit(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
    }

    /// Returns a fresh temporary name, `hint` followed by the next number
    /// (Python `ctx.new`); numbers count up from 0 across all hints.
    pub fn new_local(&mut self, hint: &str) -> String {
        let name = format!("{hint}{}", self.next_local);
        self.next_local += 1;
        name
    }

    /// Lets `flow` account `amount` extra CPU cycles (Python
    /// `ctx.add_cycles`, which calls `flow.add_extra_cycles`).
    pub fn add_cycles(&mut self, flow: &mut dyn Flow, amount: impl Into<CValue>) {
        flow.add_extra_cycles(self, amount.into());
    }

    /// Prefixes `pad` to every line emitted since the line count was `start`.
    pub(crate) fn indent_since(&mut self, start: usize, pad: &str) {
        for line in &mut self.lines[start..] {
            line.insert_str(0, pad);
        }
    }

    /// Runs `body`, then indents whatever it emitted by `pad`.
    pub(crate) fn indented<T>(&mut self, pad: &str, body: impl FnOnce(&mut Self) -> T) -> T {
        let start = self.lines.len();
        let result = body(self);
        self.indent_since(start, pad);
        result
    }
}

/// What control transfers become (Python `Flow`): the translator's
/// `ProgramFlow` turns them into labels, tail calls and dispatches, the tests'
/// [`TestFlow`] into stores to `c->pc` and returns.
///
/// The required methods are abstract in Python (they raise
/// `NotImplementedError`); the provided ones keep Python's defaults.
///
/// # Example
///
/// ```
/// use m68k_core::decode;
/// use m68k_emit::{Ctx, Flow, TestFlow, emit_insn};
///
/// struct LabelFlow;
///
/// impl Flow for LabelFlow {
///     fn goto(&mut self, ctx: &mut Ctx<'_>, target: i64) {
///         ctx.emit(format!("goto L_{target:06X};"));
///     }
///     fn branch_if(&mut self, ctx: &mut Ctx<'_>, cond: &str, target: i64) {
///         ctx.emit(format!("if ({cond}) goto L_{target:06X};"));
///     }
///     fn call(&mut self, ctx: &mut Ctx<'_>, target: i64, return_addr: i64) {
///         TestFlow.call(ctx, target, return_addr);
///     }
///     fn call_indirect(&mut self, ctx: &mut Ctx<'_>, addr: &str, return_addr: i64) {
///         TestFlow.call_indirect(ctx, addr, return_addr);
///     }
///     fn jump_indirect(&mut self, ctx: &mut Ctx<'_>, addr: &str) {
///         TestFlow.jump_indirect(ctx, addr);
///     }
///     fn ret(&mut self, ctx: &mut Ctx<'_>, addr: &str) {
///         TestFlow.ret(ctx, addr);
///     }
///     fn trap(&mut self, ctx: &mut Ctx<'_>, reason: &str) {
///         TestFlow.trap(ctx, reason);
///     }
///     fn fallthrough(&mut self, _ctx: &mut Ctx<'_>) {}
/// }
///
/// let mut rom = vec![0u8; 16];
/// rom[0..2].copy_from_slice(&0x6000u16.to_be_bytes());
/// rom[2..4].copy_from_slice(&0x0010u16.to_be_bytes());
/// let lines = emit_insn(&decode(&rom, 0), &mut LabelFlow)?;
/// assert_eq!(lines, ["{", "  goto L_000012;", "}"]);
/// # Ok::<(), m68k_emit::EmitError>(())
/// ```
pub trait Flow {
    /// Accounts `amount` extra CPU cycles, an int or a C expression that is
    /// only known at run time. The default emits
    /// `c->pending += (amount) * 7;` (seven master clocks per CPU cycle).
    fn add_extra_cycles(&mut self, ctx: &mut Ctx<'_>, amount: CValue) {
        ctx.emit(format!("c->pending += ({amount}) * 7;"));
    }

    /// Maps the address of a PC-relative operand, `value`, to the address
    /// the C code uses. The default returns it unchanged.
    fn pc_relative(&self, value: i64) -> i64 {
        value
    }

    /// Runs after a write to SR, whose next instruction is `next_pc` (an int
    /// address or a C expression). The default emits nothing.
    fn after_sr_write(&mut self, _ctx: &mut Ctx<'_>, _next_pc: CValue) {}

    /// Runs where the CPU is busy for `busy_mclk` master clocks without the
    /// bus, `condition` (a C expression) saying when if not always. The
    /// default emits nothing.
    fn refresh_skip(&mut self, _ctx: &mut Ctx<'_>, _busy_mclk: CValue, _condition: Option<&str>) {}

    /// Emits an unconditional jump to the address `target`.
    fn goto(&mut self, ctx: &mut Ctx<'_>, target: i64);

    /// Emits a jump to `target` taken when the C expression `cond_c_expr` is
    /// true.
    fn branch_if(&mut self, ctx: &mut Ctx<'_>, cond_c_expr: &str, target: i64);

    /// Emits a subroutine call to `target` that returns to `return_addr`.
    fn call(&mut self, ctx: &mut Ctx<'_>, target: i64, return_addr: i64);

    /// Emits a subroutine call to the address computed by the C expression
    /// `addr_c_expr`, returning to `return_addr`.
    fn call_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str, return_addr: i64);

    /// Emits a jump to the address computed by the C expression
    /// `addr_c_expr`.
    fn jump_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str);

    /// Emits a return to the address held by the C expression `addr_c_expr`.
    fn ret(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str);

    /// Emits a stop of the program with the message `reason`.
    fn trap(&mut self, ctx: &mut Ctx<'_>, reason: &str);

    /// Emits the continuation to the next instruction in memory.
    fn fallthrough(&mut self, ctx: &mut Ctx<'_>);
}

/// The one-instruction flow of the tests (Python `TestFlow`): every transfer
/// stores its target in `c->pc` and returns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
        let addr = py_hex(ctx.insn().addr, 6);
        ctx.emit(format!("m68k_trap(c, 0x{addr}u, \"{reason}\");"));
    }

    fn fallthrough(&mut self, ctx: &mut Ctx<'_>) {
        let insn = ctx.insn();
        let next_addr = insn.addr + i64::from(insn.length);
        ctx.emit(format!("c->pc = {};", u32_literal(next_addr)));
    }
}

/// Tells whether the operation named `name` (Python's op string, such as
/// `"move_to_sr"`) has an emitter. Every operation the decoder produces has
/// one, so this is true exactly for the decoder's names.
pub fn is_supported_op(name: &str) -> bool {
    Op::from_name(name).is_some()
}

/// Tells whether `insn` has an emitter (Python `supported`). Every decoded
/// instruction does, so this is always true; it stays so the translator can
/// mirror Python's check.
pub fn supported(insn: &Insn) -> bool {
    is_supported_op(insn.op.name())
}

/// Emits one instruction as a C block (Python `emit_insn`).
///
/// Runs the instruction's emitter with `flow` deciding the control
/// transfers, then adds `flow.fallthrough` when the instruction's flow is
/// `next`. Returns the lines `{`, the body indented by two spaces, and `}`.
///
/// # Errors
///
/// [`EmitError::Unsupported`] for an operand shape the emitter cannot
/// translate, [`EmitError::Malformed`] for an instruction that lacks a part
/// its emitter needs (neither happens for decoded instructions).
///
/// # Example
///
/// ```
/// use m68k_core::decode;
/// use m68k_emit::{TestFlow, emit_insn};
///
/// let mut rom = vec![0u8; 16];
/// rom[0..2].copy_from_slice(&0x4E71u16.to_be_bytes());
/// let lines = emit_insn(&decode(&rom, 0), &mut TestFlow)?;
/// assert_eq!(lines, ["{", "  c->pc = 0x00000002u;", "}"]);
/// # Ok::<(), m68k_emit::EmitError>(())
/// ```
pub fn emit_insn(insn: &Insn, flow: &mut dyn Flow) -> Result<Vec<String>, EmitError> {
    let mut ctx = Ctx::for_insn(insn);
    families::emitter(insn.op)(&mut ctx, flow, insn)?;
    if insn.flow == m68k_core::Flow::Next {
        flow.fallthrough(&mut ctx);
    }
    let body = ctx.into_lines();
    let mut lines = Vec::with_capacity(body.len() + 2);
    lines.push("{".to_string());
    lines.extend(body.into_iter().map(|line| format!("  {line}")));
    lines.push("}".to_string());
    Ok(lines)
}

fn malformed(insn: &Insn, field: Field) -> EmitError {
    EmitError::Malformed { op: insn.op, field }
}

/// Returns the source operand of `insn`.
///
/// # Errors
///
/// [`EmitError::Malformed`] when the instruction has none.
pub fn src(insn: &Insn) -> Result<&EA, EmitError> {
    insn.src
        .as_ref()
        .ok_or_else(|| malformed(insn, Field::Source))
}

/// Returns the destination operand of `insn`.
///
/// # Errors
///
/// [`EmitError::Malformed`] when the instruction has none.
pub fn dst(insn: &Insn) -> Result<&EA, EmitError> {
    insn.dst
        .as_ref()
        .ok_or_else(|| malformed(insn, Field::Destination))
}

/// Returns the branch target of `insn`.
///
/// # Errors
///
/// [`EmitError::Malformed`] when the instruction has none.
pub fn target(insn: &Insn) -> Result<i64, EmitError> {
    insn.target.ok_or_else(|| malformed(insn, Field::Target))
}

/// Returns the C expression of the condition of `insn` (see [`cond_expr`]).
///
/// # Errors
///
/// [`EmitError::Malformed`] when the instruction has no condition code or
/// one above 15.
pub fn condition(insn: &Insn) -> Result<&'static str, EmitError> {
    insn.cond
        .and_then(cond_expr)
        .ok_or_else(|| malformed(insn, Field::Condition))
}

/// Returns the operand size of `insn`.
///
/// # Errors
///
/// [`EmitError::Malformed`] when `Insn::size` is not 1, 2 or 4.
pub fn size(insn: &Insn) -> Result<Size, EmitError> {
    Size::from_bytes(insn.size).ok_or_else(|| malformed(insn, Field::Size))
}

/// Returns the extra field `field` of `insn` through `get`.
///
/// # Errors
///
/// [`EmitError::Malformed`] naming `field` when `get` finds nothing.
pub(crate) fn extra<'i, T>(
    insn: &'i Insn,
    field: Field,
    get: impl FnOnce(&'i m68k_core::Extra) -> Option<T>,
) -> Result<T, EmitError> {
    get(&insn.extra).ok_or_else(|| malformed(insn, field))
}

/// An effective address together with the size of the access through it;
/// the `(ea, size)` pair the Python helpers take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operand<'e> {
    ea: &'e EA,
    size: Size,
}

impl<'e> Operand<'e> {
    /// Pairs the effective address `ea` with the access size `size`.
    pub fn new(ea: &'e EA, size: Size) -> Operand<'e> {
        Operand { ea, size }
    }

    /// Returns the effective address.
    pub fn ea(self) -> &'e EA {
        self.ea
    }

    /// Returns the access size.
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

/// Computes the address of a memory operand (Python `ea_addr`).
///
/// Emits the address register update of `(An)+` and `-(An)` (by 2 for a
/// byte access through A7, which keeps the stack word-aligned) and maps
/// PC-relative addresses through `flow.pc_relative`. Returns the address as
/// a C expression, or a temporary holding it for `(An)+`.
///
/// # Errors
///
/// [`Unsupported::NoAddress`] for a register or immediate operand.
pub fn ea_addr(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
) -> Result<String, EmitError> {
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
        Mode::Dreg | Mode::Areg | Mode::Imm => return Err(Unsupported::NoAddress(ea.mode).into()),
    })
}

/// Reads an operand (Python `ea_read`).
///
/// `addr` is the operand's address when the caller has already computed it;
/// otherwise a memory operand's address is computed here. Returns a C
/// expression of the value: the register (masked below a long), the
/// immediate as a literal, or an `rd8`/`rd16`/`rd32` call.
///
/// # Errors
///
/// Those of [`ea_addr`].
pub fn ea_read(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
    addr: Option<&str>,
) -> Result<String, EmitError> {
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

/// Writes the C expression `value` to an operand (Python `ea_write`).
///
/// A data register keeps its bits above the size; an address register takes
/// a word sign-extended. `addr` is the operand's address when the caller has
/// already computed it.
///
/// # Errors
///
/// [`Unsupported::WriteToImmediate`] for an immediate operand, and those of
/// [`ea_addr`].
pub fn ea_write(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
    value: &str,
    addr: Option<&str>,
) -> Result<(), EmitError> {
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
        Mode::Imm => return Err(Unsupported::WriteToImmediate.into()),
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

/// Stores the long `value` at `addr`, a predecrement address already
/// computed, as two word writes, low word first.
///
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

/// Computes a memory operand's address ahead of its read and write
/// (Python `ea_preload_addr`), so a read-modify-write updates `(An)+` and
/// `-(An)` once.
///
/// Returns `None` for a register or immediate operand.
///
/// # Errors
///
/// Those of [`ea_addr`].
pub fn ea_preload_addr(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
) -> Result<Option<String>, EmitError> {
    if operand.is_register_or_immediate() {
        return Ok(None);
    }
    ea_addr(ctx, flow, operand).map(Some)
}

/// Prepares a read-modify-write of an operand (Python `ea_read_modify`).
///
/// Returns the preloaded address (`None` for a register or immediate) and
/// the C expression that reads the operand.
///
/// # Errors
///
/// Those of [`ea_addr`].
pub fn ea_read_modify(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
) -> Result<(Option<String>, String), EmitError> {
    if operand.is_register_or_immediate() {
        return Ok((None, ea_read(ctx, flow, operand, None)?));
    }
    let addr = ea_addr(ctx, flow, operand)?;
    let load = ea_read(ctx, flow, operand, Some(&addr))?;
    Ok((Some(addr), load))
}

/// Reads an operand into a new `uint32_t` temporary named after `hint`
/// (Python `materialize`); `addr` as in [`ea_read`].
///
/// Returns the temporary's name.
///
/// # Errors
///
/// Those of [`ea_read`].
pub fn materialize(
    ctx: &mut Ctx<'_>,
    flow: &dyn Flow,
    operand: Operand<'_>,
    addr: Option<&str>,
    hint: &str,
) -> Result<String, EmitError> {
    let name = ctx.new_local(hint);
    let value = ea_read(ctx, flow, operand, addr)?;
    ctx.emit(format!("uint32_t {name} = {value};"));
    Ok(name)
}

/// Stores the C expression `expression` in a new `uint32_t` temporary named
/// after `hint` (Python `materialize_expression`); returns its name.
pub fn materialize_expression(ctx: &mut Ctx<'_>, expression: &str, hint: &str) -> String {
    let name = ctx.new_local(hint);
    ctx.emit(format!("uint32_t {name} = {expression};"));
    name
}

/// Stores the word `value` sign-extended to a long in a new temporary named
/// after `hint` (Python `sign_extend_word`); returns its name.
pub fn sign_extend_word(ctx: &mut Ctx<'_>, value: &str, hint: &str) -> String {
    let name = ctx.new_local(hint);
    ctx.emit(format!(
        "uint32_t {name} = (uint32_t)(int32_t)(int16_t)({value});"
    ));
    name
}

/// Stores `expression` masked to `size` in a new temporary named after
/// `hint` (Python `mask_result`); returns its name.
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

/// Returns the C expression of the 68000 condition code `cond` (Python
/// `cond_expr`), from `"1"` for T (0) to the LE test (15); `None` above 15.
pub fn cond_expr(cond: u8) -> Option<&'static str> {
    CONDITIONS.get(usize::from(cond)).copied()
}

/// Emits N and Z from the C expression `value` of `size` (Python `set_nz`).
/// With `accumulate`, Z stays clear once clear, as ADDX, SUBX and NEGX need
/// for multi-precision arithmetic.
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

/// Emits V and C cleared (Python `set_vc_clear`).
pub fn set_vc_clear(ctx: &mut Ctx<'_>) {
    ctx.emit("c->v = 0;");
    ctx.emit("c->c = 0;");
}

/// Emits the flags of a logical result `value` of `size`: N and Z from it,
/// V and C cleared (Python `set_logic_flags`).
pub fn set_logic_flags(ctx: &mut Ctx<'_>, value: &str, size: Size) {
    set_nz(ctx, value, size, false);
    set_vc_clear(ctx);
}

/// The operands of [`flag_add`] and [`flag_sub`], all C expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagInputs<'a> {
    /// The source operand.
    pub src: &'a str,
    /// The destination operand before the operation.
    pub dst: &'a str,
    /// The masked result.
    pub result: &'a str,
    /// The operation size.
    pub size: Size,
    /// The X bit added in (ADDX) or subtracted (SUBX, NEGX), if any.
    pub extend: Option<&'a str>,
    /// Whether Z accumulates, as in [`set_nz`].
    pub accumulate: bool,
}

fn extend_term(extend: Option<&str>) -> String {
    extend.map_or_else(String::new, |extend| format!(" + (uint64_t)({extend})"))
}

/// Emits X, C, V, N and Z of an addition (Python `flag_add`).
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

/// Emits X, C, V, N and Z of a subtraction `dst - src` (Python `flag_sub`).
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

/// Emits C, V, N and Z of a comparison `dst - src` whose masked difference
/// is `result`; X is left alone (Python `flag_cmp`).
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

#[cfg(test)]
mod tests {
    use m68k_core::decode;

    use super::*;

    fn nop() -> Insn {
        Insn::new(0x2000, 4, Op::Nop)
    }

    fn ea(mode: Mode, reg: u8) -> EA {
        EA::with_reg(mode, reg)
    }

    fn lines_of(run: impl FnOnce(&mut Ctx<'_>)) -> Vec<String> {
        let insn = nop();
        let mut ctx = Ctx::for_insn(&insn);
        run(&mut ctx);
        ctx.into_lines()
    }

    /// A flow that records each hook call, to see that the defaults are
    /// overridable and that `Ctx::add_cycles` goes through the flow.
    #[derive(Debug, Default)]
    struct RecordingFlow(Vec<String>);

    impl Flow for RecordingFlow {
        fn add_extra_cycles(&mut self, _ctx: &mut Ctx<'_>, amount: CValue) {
            self.0.push(format!("extra {amount}"));
        }
        fn goto(&mut self, _ctx: &mut Ctx<'_>, target: i64) {
            self.0.push(format!("goto {target}"));
        }
        fn branch_if(&mut self, _ctx: &mut Ctx<'_>, _cond: &str, _target: i64) {}
        fn call(&mut self, _ctx: &mut Ctx<'_>, _target: i64, _return_addr: i64) {}
        fn call_indirect(&mut self, _ctx: &mut Ctx<'_>, _addr: &str, _return_addr: i64) {}
        fn jump_indirect(&mut self, _ctx: &mut Ctx<'_>, _addr: &str) {}
        fn ret(&mut self, _ctx: &mut Ctx<'_>, _addr: &str) {}
        fn trap(&mut self, _ctx: &mut Ctx<'_>, _reason: &str) {}
        fn fallthrough(&mut self, _ctx: &mut Ctx<'_>) {
            self.0.push("fallthrough".to_string());
        }
    }

    #[test]
    fn size_converts_and_measures() {
        assert_eq!(Size::from_bytes(2), Some(Size::Word));
        assert_eq!(Size::from_bytes(0), None);
        assert_eq!(Size::from_bytes(3), None);
        assert_eq!(Size::Byte.bytes(), 1);
        assert_eq!(Size::Long.bits(), 32);
        assert_eq!(Size::Word.mask(), 0xFFFF);
        assert_eq!(Size::Long.mask(), 0xFFFF_FFFF);
    }

    #[test]
    fn errors_carry_the_python_messages() {
        assert_eq!(
            EmitError::from(Unsupported::NoAddress(Mode::Dreg)).to_string(),
            "no address for mode 'dreg'"
        );
        assert_eq!(
            Unsupported::WriteToImmediate.to_string(),
            "write to an immediate operand"
        );
        let malformed = EmitError::Malformed {
            op: Op::Movem,
            field: Field::Regs,
        };
        assert_eq!(malformed.to_string(), "movem has no regs");
        assert_eq!(malformed.kind(), "Malformed");
        assert_eq!(
            EmitError::from(Unsupported::WriteToImmediate).kind(),
            "Unsupported"
        );
        assert_eq!(Field::Destination.to_string(), "destination operand");
    }

    #[test]
    fn cvalue_displays_like_a_python_f_string() {
        assert_eq!(CValue::from(-2).to_string(), "-2");
        assert_eq!(CValue::from("2 * n0").to_string(), "2 * n0");
        assert_eq!(
            CValue::from(String::from("x")),
            CValue::Expr("x".to_string())
        );
    }

    #[test]
    fn literals_format_like_python() {
        assert_eq!(mask_literal(Size::Byte), "0x000000FFu");
        assert_eq!(u32_literal(-1), "0xFFFFFFFFu");
        assert_eq!(u32_literal(0x1_0000_1234), "0x00001234u");
        assert_eq!(constant(0x1234_5678, Size::Byte), "0x78u");
        assert_eq!(constant(0x1234_5678, Size::Word), "0x5678u");
        assert_eq!(py_hex(-5, 6), "-00005");
        assert_eq!(py_hex(0x1000, 6), "001000");
        assert_eq!(py_hex(0x1234567, 6), "1234567");
    }

    #[test]
    fn ctx_numbers_temporaries_across_hints() {
        let insn = nop();
        let mut ctx = Ctx::for_insn(&insn);
        assert_eq!(ctx.new_local("src"), "src0");
        assert_eq!(ctx.new_local("dst"), "dst1");
        ctx.emit("a;");
        assert_eq!(ctx.lines(), ["a;"]);
        assert_eq!(ctx.insn().op, Op::Nop);
    }

    #[test]
    fn ctx_indents_what_a_body_emits() {
        let lines = lines_of(|ctx| {
            ctx.emit("before;");
            let value = ctx.indented("  ", |ctx| {
                ctx.emit("inside;");
                7
            });
            assert_eq!(value, 7);
            let start = ctx.lines().len();
            ctx.emit("late;");
            ctx.indent_since(start, "    ");
        });
        assert_eq!(lines, ["before;", "  inside;", "    late;"]);
    }

    #[test]
    fn ctx_add_cycles_goes_through_the_flow() {
        let insn = nop();
        let mut ctx = Ctx::for_insn(&insn);
        let mut flow = RecordingFlow::default();
        ctx.add_cycles(&mut flow, 4);
        assert_eq!(flow.0, ["extra 4"]);
        assert!(ctx.lines().is_empty());
    }

    #[test]
    fn flow_defaults_match_python() {
        let lines = lines_of(|ctx| {
            let mut flow = TestFlow;
            flow.add_extra_cycles(ctx, CValue::Int(-2));
            flow.after_sr_write(ctx, CValue::Int(0x2004));
            flow.refresh_skip(ctx, CValue::Int(14), Some("n != 0"));
            assert_eq!(flow.pc_relative(0x1234), 0x1234);
        });
        assert_eq!(lines, ["c->pending += (-2) * 7;"]);
    }

    #[test]
    fn test_flow_transfers() {
        let lines = lines_of(|ctx| {
            let mut flow = TestFlow;
            flow.goto(ctx, 0x3000);
            flow.branch_if(ctx, "c->z", 0x1FF0);
            flow.call(ctx, 0x3000, 0x2004);
            flow.call_indirect(ctx, "c->a[0]", 0x2004);
            flow.jump_indirect(ctx, "c->a[1]");
            flow.ret(ctx, "ret0");
            flow.trap(ctx, "chk");
            flow.fallthrough(ctx);
        });
        assert_eq!(
            lines,
            [
                "c->pc = 0x00003000u;",
                "return;",
                "if (c->z) {",
                "  c->pc = 0x00001FF0u;",
                "  return;",
                "}",
                "c->a[7] -= 4;",
                "wr32(c->a[7], 0x00002004u);",
                "c->pc = 0x00003000u;",
                "return;",
                "uint32_t target0 = c->a[0];",
                "c->a[7] -= 4;",
                "wr32(c->a[7], 0x00002004u);",
                "c->pc = target0;",
                "return;",
                "c->pc = c->a[1];",
                "return;",
                "c->pc = ret0;",
                "return;",
                "m68k_trap(c, 0x002000u, \"chk\");",
                "c->pc = 0x00002004u;",
            ]
        );
    }

    #[test]
    fn every_decoder_op_is_supported() {
        assert!(Op::ALL.iter().all(|op| is_supported_op(op.name())));
        assert!(!is_supported_op("no_such_op"));
        assert!(supported(&nop()));
    }

    #[test]
    fn emit_insn_wraps_the_body_and_falls_through() {
        let mut rom = vec![0u8; 16];
        rom[0..2].copy_from_slice(&0x76FFu16.to_be_bytes());
        let lines = emit_insn(&decode(&rom, 0), &mut TestFlow).expect("moveq emits");
        assert_eq!(
            lines,
            [
                "{",
                "  uint32_t src0 = 0xFFFFFFFFu;",
                "  c->d[3] = src0;",
                "  c->n = (uint8_t)(((uint32_t)(src0) >> 31) & 1);",
                "  c->z = (uint8_t)((((uint32_t)(src0) & 0xFFFFFFFFu) == 0));",
                "  c->v = 0;",
                "  c->c = 0;",
                "  c->pc = 0x00000002u;",
                "}",
            ]
        );
        let mut flow = RecordingFlow::default();
        emit_insn(&decode(&rom, 0), &mut flow).expect("moveq emits");
        assert_eq!(flow.0, ["fallthrough"]);
    }

    #[test]
    fn emit_insn_reports_unsupported_shapes() {
        let mut insn = Insn::new(0, 2, Op::Lea);
        insn.src = Some(ea(Mode::Dreg, 1));
        insn.dst = Some(ea(Mode::Areg, 0));
        assert_eq!(
            emit_insn(&insn, &mut TestFlow),
            Err(EmitError::Unsupported(Unsupported::NoAddress(Mode::Dreg)))
        );
    }

    #[test]
    fn accessors_report_missing_parts() {
        let mut insn = nop();
        assert_eq!(
            src(&insn),
            Err(EmitError::Malformed {
                op: Op::Nop,
                field: Field::Source
            })
        );
        assert!(dst(&insn).is_err());
        assert!(target(&insn).is_err());
        assert!(condition(&insn).is_err());
        assert!(size(&insn).is_err());
        assert!(extra(&insn, Field::Vector, |extra| extra.vector).is_err());
        insn.src = Some(ea(Mode::Dreg, 1));
        insn.dst = Some(ea(Mode::Dreg, 2));
        insn.target = Some(0x100);
        insn.cond = Some(7);
        insn.size = 4;
        insn.extra.vector = Some(3);
        assert_eq!(src(&insn).map(|ea| ea.reg), Ok(1));
        assert_eq!(dst(&insn).map(|ea| ea.reg), Ok(2));
        assert_eq!(target(&insn), Ok(0x100));
        assert_eq!(condition(&insn), Ok("c->z"));
        assert_eq!(size(&insn), Ok(Size::Long));
        assert_eq!(extra(&insn, Field::Vector, |extra| extra.vector), Ok(3));
        insn.cond = Some(16);
        assert!(condition(&insn).is_err());
    }

    #[test]
    fn operand_pairs_an_address_with_a_size() {
        let stack = ea(Mode::Postinc, 7);
        let operand = Operand::new(&stack, Size::Byte);
        assert_eq!(operand.ea().reg, 7);
        assert_eq!(operand.size(), Size::Byte);
        assert_eq!(operand.address_step(), 2);
        assert_eq!(
            Operand::new(&ea(Mode::Postinc, 6), Size::Byte).address_step(),
            1
        );
        assert!(Operand::new(&ea(Mode::Imm, 0), Size::Word).is_register_or_immediate());
        assert!(!operand.is_register_or_immediate());
    }

    #[test]
    fn ea_addr_covers_every_addressing_mode() {
        let flow = TestFlow;
        let addr = |ctx: &mut Ctx<'_>, operand: EA, size| {
            ea_addr(ctx, &flow, Operand::new(&operand, size))
        };
        let lines = lines_of(|ctx| {
            assert_eq!(
                addr(ctx, ea(Mode::Ind, 4), Size::Word),
                Ok("c->a[4]".into())
            );
            assert_eq!(
                addr(ctx, ea(Mode::Postinc, 7), Size::Byte),
                Ok("ea0".into())
            );
            assert_eq!(
                addr(ctx, ea(Mode::Predec, 3), Size::Long),
                Ok("c->a[3]".into())
            );
            let disp = EA {
                disp: -4,
                xreg: 5,
                xareg: true,
                ..ea(Mode::Index, 2)
            };
            assert_eq!(
                addr(ctx, disp, Size::Word),
                Ok(
                    "(c->a[2] + 0xFFFFFFFCu + (uint32_t)(int32_t)(int16_t)(c->a[5] & 0xFFFFu))"
                        .into()
                )
            );
            let pc_index = EA {
                xreg: 1,
                xlong: true,
                value: 0x1234,
                ..ea(Mode::Pcindex, 0)
            };
            assert_eq!(
                addr(ctx, pc_index, Size::Word),
                Ok("(0x00001234u + c->d[1])".into())
            );
            let absolute = EA {
                value: 0xFFFF_8000,
                ..ea(Mode::Absw, 0)
            };
            assert_eq!(addr(ctx, absolute, Size::Long), Ok("0xFFFF8000u".into()));
            assert_eq!(
                addr(ctx, ea(Mode::Areg, 1), Size::Long),
                Err(Unsupported::NoAddress(Mode::Areg).into())
            );
        });
        assert_eq!(
            lines,
            [
                "uint32_t ea0 = c->a[7];",
                "c->a[7] += 2u;",
                "c->a[3] -= 4u;"
            ]
        );
    }

    #[test]
    fn ea_addr_maps_pc_relative_addresses_through_the_flow() {
        struct HighFlow;
        impl Flow for HighFlow {
            fn pc_relative(&self, value: i64) -> i64 {
                value | 0xFF00_0000
            }
            fn goto(&mut self, _: &mut Ctx<'_>, _: i64) {}
            fn branch_if(&mut self, _: &mut Ctx<'_>, _: &str, _: i64) {}
            fn call(&mut self, _: &mut Ctx<'_>, _: i64, _: i64) {}
            fn call_indirect(&mut self, _: &mut Ctx<'_>, _: &str, _: i64) {}
            fn jump_indirect(&mut self, _: &mut Ctx<'_>, _: &str) {}
            fn ret(&mut self, _: &mut Ctx<'_>, _: &str) {}
            fn trap(&mut self, _: &mut Ctx<'_>, _: &str) {}
            fn fallthrough(&mut self, _: &mut Ctx<'_>) {}
        }
        let pc = EA {
            value: 0x1234,
            ..ea(Mode::Pcdisp, 0)
        };
        lines_of(|ctx| {
            assert_eq!(
                ea_addr(ctx, &HighFlow, Operand::new(&pc, Size::Word)),
                Ok("0xFF001234u".into())
            );
        });
    }

    #[test]
    fn ea_read_reads_registers_immediates_and_memory() {
        let flow = TestFlow;
        let immediate = EA::imm(0x1234_5678);
        let absolute = EA {
            value: 0xFFFF_8000,
            ..ea(Mode::Absw, 0)
        };
        lines_of(|ctx| {
            let read = |ctx: &mut Ctx<'_>, operand: &EA, size, addr| {
                ea_read(ctx, &flow, Operand::new(operand, size), addr)
            };
            assert_eq!(
                read(ctx, &ea(Mode::Dreg, 1), Size::Word, None),
                Ok("(c->d[1] & 0x0000FFFFu)".into())
            );
            assert_eq!(
                read(ctx, &ea(Mode::Areg, 2), Size::Long, None),
                Ok("c->a[2]".into())
            );
            assert_eq!(read(ctx, &immediate, Size::Byte, None), Ok("0x78u".into()));
            assert_eq!(
                read(ctx, &absolute, Size::Long, None),
                Ok("rd32(0xFFFF8000u)".into())
            );
            assert_eq!(
                read(ctx, &ea(Mode::Ind, 6), Size::Byte, Some("ea9")),
                Ok("rd8(ea9)".into())
            );
        });
    }

    #[test]
    fn ea_write_keeps_register_bits_and_refuses_immediates() {
        let flow = TestFlow;
        let lines = lines_of(|ctx| {
            let write = |ctx: &mut Ctx<'_>, operand: &EA, size| {
                ea_write(ctx, &flow, Operand::new(operand, size), "v", None)
            };
            write(ctx, &ea(Mode::Dreg, 4), Size::Byte).expect("data register");
            write(ctx, &ea(Mode::Areg, 4), Size::Word).expect("address register");
            let disp = EA {
                disp: 8,
                ..ea(Mode::Disp, 1)
            };
            write(ctx, &disp, Size::Word).expect("memory");
            assert_eq!(
                write(ctx, &EA::imm(1), Size::Word),
                Err(Unsupported::WriteToImmediate.into())
            );
        });
        assert_eq!(
            lines,
            [
                "c->d[4] = (c->d[4] & 0xFFFFFF00u) | ((v) & 0x000000FFu);",
                "c->a[4] = (uint32_t)(int32_t)(int16_t)(v);",
                "wr16((c->a[1] + 0x00000008u), v);",
            ]
        );
    }

    #[test]
    fn write_predecrement_long_writes_the_low_word_first() {
        let lines = lines_of(|ctx| write_predecrement_long(ctx, "c->a[7]", "src0"));
        assert_eq!(
            lines,
            [
                "uint32_t stored0 = src0;",
                "wr16((c->a[7]) + 2u, (uint16_t)(stored0));",
                "wr16(c->a[7], (uint16_t)(stored0 >> 16));",
            ]
        );
    }

    #[test]
    fn preload_and_read_modify_compute_the_address_once() {
        let flow = TestFlow;
        let lines = lines_of(|ctx| {
            let register = ea(Mode::Dreg, 0);
            assert_eq!(
                ea_preload_addr(ctx, &flow, Operand::new(&register, Size::Word)),
                Ok(None)
            );
            let postinc = ea(Mode::Postinc, 1);
            assert_eq!(
                ea_preload_addr(ctx, &flow, Operand::new(&postinc, Size::Word)),
                Ok(Some("ea0".into()))
            );
            let indirect = ea(Mode::Ind, 6);
            assert_eq!(
                ea_read_modify(ctx, &flow, Operand::new(&indirect, Size::Byte)),
                Ok((Some("c->a[6]".into()), "rd8(c->a[6])".into()))
            );
            assert_eq!(
                ea_read_modify(ctx, &flow, Operand::new(&register, Size::Long)),
                Ok((None, "c->d[0]".into()))
            );
        });
        assert_eq!(lines, ["uint32_t ea0 = c->a[1];", "c->a[1] += 2u;"]);
    }

    #[test]
    fn temporaries_hold_reads_and_expressions() {
        let flow = TestFlow;
        let lines = lines_of(|ctx| {
            let indirect = ea(Mode::Ind, 6);
            let operand = Operand::new(&indirect, Size::Word);
            assert_eq!(
                materialize(ctx, &flow, operand, None, "src"),
                Ok("src0".into())
            );
            assert_eq!(materialize_expression(ctx, "c->x", "x"), "x1");
            assert_eq!(sign_extend_word(ctx, "w", "src"), "src2");
            assert_eq!(mask_result(ctx, "a + b", Size::Byte, "res"), "res3");
        });
        assert_eq!(
            lines,
            [
                "uint32_t src0 = rd16(c->a[6]);",
                "uint32_t x1 = c->x;",
                "uint32_t src2 = (uint32_t)(int32_t)(int16_t)(w);",
                "uint32_t res3 = (uint32_t)(a + b) & 0x000000FFu;",
            ]
        );
    }

    #[test]
    fn cond_expr_covers_the_sixteen_codes() {
        assert_eq!(cond_expr(0), Some("1"));
        assert_eq!(cond_expr(7), Some("c->z"));
        assert_eq!(cond_expr(15), Some("(c->z || (c->n ^ c->v))"));
        assert_eq!(cond_expr(16), None);
    }

    #[test]
    fn logic_flags() {
        let lines = lines_of(|ctx| {
            set_nz(ctx, "r", Size::Word, true);
            set_logic_flags(ctx, "q", Size::Byte);
            set_vc_clear(ctx);
        });
        assert_eq!(
            lines,
            [
                "c->n = (uint8_t)(((uint32_t)(r) >> 15) & 1);",
                "c->z = (uint8_t)(c->z && (((uint32_t)(r) & 0x0000FFFFu) == 0));",
                "c->n = (uint8_t)(((uint32_t)(q) >> 7) & 1);",
                "c->z = (uint8_t)((((uint32_t)(q) & 0x000000FFu) == 0));",
                "c->v = 0;",
                "c->c = 0;",
                "c->v = 0;",
                "c->c = 0;",
            ]
        );
    }

    #[test]
    fn arithmetic_flags() {
        let lines = lines_of(|ctx| {
            let extended = FlagInputs {
                src: "s",
                dst: "d",
                result: "r",
                size: Size::Byte,
                extend: Some("x0"),
                accumulate: true,
            };
            flag_add(ctx, &extended);
            let plain = FlagInputs {
                size: Size::Long,
                extend: None,
                accumulate: false,
                ..extended
            };
            flag_sub(ctx, &plain);
            flag_cmp(ctx, "s", "d", "r", Size::Word);
        });
        assert_eq!(
            lines,
            [
                "c->x = c->c = (uint8_t)(((uint64_t)(s) + (uint64_t)(d) + (uint64_t)(x0)) > 0x000000FFu);",
                "c->v = (uint8_t)((((((uint32_t)(s) ^ (uint32_t)(r)) & ((uint32_t)(d) ^ (uint32_t)(r))) >> 7) & 1));",
                "c->n = (uint8_t)(((uint32_t)(r) >> 7) & 1);",
                "c->z = (uint8_t)(c->z && (((uint32_t)(r) & 0x000000FFu) == 0));",
                "c->x = c->c = (uint8_t)((uint64_t)(d) < ((uint64_t)(s)));",
                "c->v = (uint8_t)((((((uint32_t)(s) ^ (uint32_t)(d)) & ((uint32_t)(r) ^ (uint32_t)(d))) >> 31) & 1));",
                "c->n = (uint8_t)(((uint32_t)(r) >> 31) & 1);",
                "c->z = (uint8_t)((((uint32_t)(r) & 0xFFFFFFFFu) == 0));",
                "c->c = (uint8_t)((uint64_t)(d) < (uint64_t)(s));",
                "c->v = (uint8_t)((((((uint32_t)(s) ^ (uint32_t)(d)) & ((uint32_t)(r) ^ (uint32_t)(d))) >> 15) & 1));",
                "c->n = (uint8_t)(((uint32_t)(r) >> 15) & 1);",
                "c->z = (uint8_t)((((uint32_t)(r) & 0x0000FFFFu) == 0));",
            ]
        );
    }

    #[test]
    fn index_term_sign_extends_a_word_index() {
        let word = EA {
            xreg: 3,
            ..ea(Mode::Index, 0)
        };
        assert_eq!(
            index_term(&word),
            "(uint32_t)(int32_t)(int16_t)(c->d[3] & 0xFFFFu)"
        );
        let long = EA {
            xreg: 2,
            xareg: true,
            xlong: true,
            ..ea(Mode::Index, 0)
        };
        assert_eq!(index_term(&long), "c->a[2]");
    }
}
