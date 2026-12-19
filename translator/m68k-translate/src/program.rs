//! Whole-program translation, a port of `tools/m68k/program.py`: one 68000
//! function becomes one C function.
//!
//! [`Program`] owns the decisions the per-instruction emitters must not make:
//! which branch targets are labels of the same function, which are entries of
//! other translated functions (tail calls) and which are addresses outside the
//! translated image (dispatched through `m68k_jump`). [`ProgramFlow`] is the
//! [`Flow`] the emitters see while a game function is translated.

use std::collections::{BTreeMap, BTreeSet};

use m68k_analysis::python::{hex06, repr_str, strip};
use m68k_analysis::{Analysis, Function, IndexMap};
use m68k_core::{Insn, Mode, Op, Segment, base_cost, format_insn};
use m68k_emit::{CValue, Ctx, EmitError, Flow, emit_insn, supported, u32_literal};

use crate::error::{ErrorKind, TranslateError};

/// First address of the hardware window (`HARDWARE_START`).
pub const HARDWARE_START: i64 = 0xA0_0000;
/// Last address of the hardware window (`HARDWARE_END`).
pub const HARDWARE_END: i64 = 0xDF_FFFF;

const TERMINAL_PREFIXES: [&str; 4] = [
    "goto ",
    "return;",
    "__attribute__((musttail)) return",
    "m68k_trap(",
];

/// Masks `addr` to the 24-bit address space (`mask`).
pub fn mask(addr: i64) -> i64 {
    i64::from(m68k_core::mask(addr))
}

/// The instruction's branch, call or jump target, failing as Python's
/// `mask(insn.target)` does when there is none.
pub(crate) fn masked_target(insn: &Insn) -> Result<i64, TranslateError> {
    insn.target.map(mask).ok_or_else(|| {
        TranslateError::new(
            ErrorKind::TypeError,
            "unsupported operand type(s) for &: 'NoneType' and 'int'",
        )
    })
}

/// Escapes `text` for a C string literal (`_c_string`): backslashes and
/// double quotes.
pub fn c_string(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Upper bound of the generated data-dependent extra of `insn`, in CPU cycles
/// (`extra_max_cycles`).
///
/// Returns `None` when there is no rule for the extra of that operation; the
/// sync-list check then refuses to bound a lump through it.
pub fn extra_max_cycles(insn: &Insn) -> Option<i64> {
    match insn.op {
        Op::Bcc => Some(if insn.length == 2 { 0 } else { 2 }),
        Op::Dbcc | Op::Bchg | Op::Bclr | Op::Bset => Some(2),
        Op::Scc => {
            let to_data_register = insn.dst.is_some_and(|dst| dst.mode == Mode::Dreg);
            Some(if to_data_register && insn.cond != Some(0) {
                2
            } else {
                0
            })
        }
        Op::Movem => {
            let count = insn.extra.regs.as_ref().map_or(0, Vec::len) as i64;
            Some(count * if insn.size == 4 { 8 } else { 4 })
        }
        Op::Asl | Op::Asr | Op::Lsl | Op::Lsr | Op::Rol | Op::Ror | Op::Roxl | Op::Roxr => {
            Some(match insn.src {
                None => 0,
                Some(src) if src.mode == Mode::Imm => 2 * i64::from(src.value),
                Some(_) => 2 * 63,
            })
        }
        Op::Mulu | Op::Muls => Some(32),
        Op::Divu => Some(136),
        Op::Divs => Some(156),
        _ => None,
    }
}

/// Whether an instruction's static operands touch the hardware window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HardwareAccess {
    /// An absolute operand inside 0xA00000-0xDFFFFF.
    Yes,
    /// No operand can reach hardware.
    No,
    /// A register-indirect operand, whose run-time address is unknown here.
    Unknown,
}

impl HardwareAccess {
    /// The Python string: `"yes"`, `"no"` or `"unknown"`.
    pub fn name(self) -> &'static str {
        match self {
            HardwareAccess::Yes => "yes",
            HardwareAccess::No => "no",
            HardwareAccess::Unknown => "unknown",
        }
    }
}

fn reads_no_operand(insn: &Insn) -> bool {
    matches!(insn.op, Op::Lea | Op::Jmp | Op::Jsr | Op::Pea)
}

fn in_hardware_window(value: u32) -> Option<i64> {
    let value = mask(i64::from(value));
    (HARDWARE_START..=HARDWARE_END)
        .contains(&value)
        .then_some(value)
}

/// Classifies the static operands of `insn` (`hardware_access`).
pub fn hardware_access(insn: &Insn) -> HardwareAccess {
    if reads_no_operand(insn) {
        return HardwareAccess::No;
    }
    let mut result = HardwareAccess::No;
    for operand in [insn.src, insn.dst].into_iter().flatten() {
        match operand.mode {
            Mode::Absw | Mode::Absl => {
                if in_hardware_window(operand.value).is_some() {
                    return HardwareAccess::Yes;
                }
            }
            Mode::Ind | Mode::Postinc | Mode::Predec | Mode::Disp | Mode::Index => {
                result = HardwareAccess::Unknown;
            }
            Mode::Dreg | Mode::Areg | Mode::Pcdisp | Mode::Pcindex | Mode::Imm => {}
        }
    }
    result
}

/// The first absolute operand of `insn` inside the hardware window, masked
/// (`hardware_address`), or `None`.
pub fn hardware_address(insn: &Insn) -> Option<i64> {
    if reads_no_operand(insn) {
        return None;
    }
    [insn.src, insn.dst]
        .into_iter()
        .flatten()
        .filter(|operand| matches!(operand.mode, Mode::Absw | Mode::Absl))
        .find_map(|operand| in_hardware_window(operand.value))
}

/// Whether `insn` writes the status register (`writes_sr`).
pub fn writes_sr(insn: &Insn) -> bool {
    matches!(
        insn.op,
        Op::MoveToSr | Op::OriSr | Op::AndiSr | Op::EoriSr | Op::Rte
    )
}

/// Counters of one translation (`ProgramStats`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgramStats {
    /// Instructions translated.
    pub instructions: u64,
    /// Instructions left as traps, by operation name.
    pub untranslated: BTreeMap<&'static str, u64>,
    /// Transfers emitted as tail calls.
    pub tail_calls: u64,
    /// Calls dispatched through `m68k_jump`.
    pub jump_calls: u64,
}

impl ProgramStats {
    /// Adds the counts of `other` to these.
    pub fn merge(&mut self, other: &ProgramStats) {
        self.instructions += other.instructions;
        for (&op, &count) in &other.untranslated {
            *self.untranslated.entry(op).or_default() += count;
        }
        self.tail_calls += other.tail_calls;
        self.jump_calls += other.jump_calls;
    }
}

/// What one instruction costs in master clocks (`Program.costs` values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstructionCost {
    /// Base cost in master clocks.
    pub cost: i64,
    /// Whether the generated code adds a data-dependent extra.
    pub extra: bool,
    /// Upper bound of that extra in master clocks; `None` when unbounded.
    pub max_extra: Option<i64>,
}

/// The [`Flow`] of one game function (`ProgramFlow`).
pub struct ProgramFlow<'a> {
    program: &'a Program,
    function: &'a Function,
    stats: &'a mut ProgramStats,
}

impl<'a> ProgramFlow<'a> {
    /// A flow for `function` of `program` that counts into `stats`.
    pub fn new(
        program: &'a Program,
        function: &'a Function,
        stats: &'a mut ProgramStats,
    ) -> ProgramFlow<'a> {
        ProgramFlow {
            program,
            function,
            stats,
        }
    }

    fn following(&self, addr: i64) -> Option<i64> {
        let position = self.function.insns.position(&addr)?;
        self.function
            .insns
            .get_index(position + 1)
            .map(|(&next, _)| next)
    }

    fn in_body(&self, target: i64) -> bool {
        self.function.insns.contains_key(&target)
    }

    fn jump(&mut self, ctx: &mut Ctx<'_>, target: i64) {
        let target = mask(target);
        if self.in_body(target) {
            ctx.emit(format!("goto L_{target:06X};"));
        } else if self.program.is_translated(target) {
            self.stats.tail_calls += 1;
            ctx.emit(format!(
                "__attribute__((musttail)) return fn_{target:06X}(c);"
            ));
        } else {
            ctx.emit(format!("c->pc = {};", u32_literal(target)));
            ctx.emit(format!("c->jump_from = 0x{:06X}u;", ctx.insn().addr));
            ctx.emit("c->jump_kind = 'j';");
            ctx.emit("__attribute__((musttail)) return m68k_jump(c);");
        }
    }

    fn push_return(&self, ctx: &mut Ctx<'_>, return_addr: i64) {
        ctx.emit("c->a[7] -= 4;");
        ctx.emit(format!(
            "wr32(c->a[7], {});",
            u32_literal(self.program.logical_pc(return_addr))
        ));
        ctx.emit("return_slot = c->a[7];");
    }

    fn resume(&self, ctx: &mut Ctx<'_>, return_addr: i64) {
        let resume_pc = u32_literal(mask(return_addr));
        ctx.emit("#ifdef M68K_TRACE");
        ctx.emit(format!(
            "if ((c->pc & 0xFFFFFFu) != {resume_pc}) m68k_stack_abandon(c, return_slot);"
        ));
        ctx.emit("#endif");
        ctx.emit(format!(
            "while ((c->pc & 0xFFFFFFu) != {resume_pc}) {{ \
             if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return; }}"
        ));
    }

    fn dispatch_call(&mut self, ctx: &mut Ctx<'_>, pc: String) {
        self.stats.jump_calls += 1;
        ctx.emit(format!("c->pc = {pc};"));
        ctx.emit(format!("c->jump_from = 0x{:06X}u;", ctx.insn().addr));
        ctx.emit("c->jump_kind = 'c';");
        ctx.emit("m68k_jump(c);");
    }
}

impl Flow for ProgramFlow<'_> {
    fn pc_relative(&self, value: i64) -> i64 {
        self.program.logical_pc(value)
    }

    fn after_sr_write(&mut self, ctx: &mut Ctx<'_>, next_pc: CValue) {
        let next_pc = match next_pc {
            CValue::Int(addr) => u32_literal(self.program.logical_pc(addr)),
            CValue::Expr(expression) => expression,
        };
        ctx.emit(format!(
            "if (c->irq > c->imask && m68k_irq_in_insn(c, {next_pc})) return;"
        ));
    }

    fn refresh_skip(&mut self, ctx: &mut Ctx<'_>, busy_mclk: CValue, condition: Option<&str>) {
        let call = format!("m68k_refresh_skip(c, {busy_mclk});");
        ctx.emit(match condition {
            None => call,
            Some(condition) => format!("if ({condition}) {call}"),
        });
    }

    fn goto(&mut self, ctx: &mut Ctx<'_>, target: i64) {
        let target = mask(target);
        if Some(target) == self.following(ctx.insn().addr) {
            return;
        }
        self.jump(ctx, target);
    }

    fn branch_if(&mut self, ctx: &mut Ctx<'_>, cond_c_expr: &str, target: i64) {
        let target = mask(target);
        let insn = ctx.insn();
        let next_addr = insn.addr + i64::from(insn.length);
        if Some(target) == self.following(insn.addr) && target == next_addr {
            return;
        }
        if self.in_body(target) {
            ctx.emit(format!("if ({cond_c_expr}) goto L_{target:06X};"));
        } else if self.program.is_translated(target) {
            self.stats.tail_calls += 1;
            ctx.emit(format!("if ({cond_c_expr}) {{"));
            ctx.emit(format!(
                "  __attribute__((musttail)) return fn_{target:06X}(c);"
            ));
            ctx.emit("}");
        } else {
            ctx.emit(format!("if ({cond_c_expr}) {{"));
            ctx.emit(format!("  c->pc = {};", u32_literal(target)));
            ctx.emit(format!("  c->jump_from = 0x{:06X}u;", insn.addr));
            ctx.emit("  c->jump_kind = 'j';");
            ctx.emit("  __attribute__((musttail)) return m68k_jump(c);");
            ctx.emit("}");
        }
    }

    fn call(&mut self, ctx: &mut Ctx<'_>, target: i64, return_addr: i64) {
        let target = mask(target);
        self.push_return(ctx, return_addr);
        if self.program.is_translated(target) {
            ctx.emit(format!("fn_{target:06X}(c);"));
        } else {
            self.dispatch_call(ctx, u32_literal(target));
        }
        self.resume(ctx, return_addr);
        self.goto(ctx, return_addr);
    }

    fn call_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str, return_addr: i64) {
        let local = ctx.new_local("target");
        ctx.emit(format!("uint32_t {local} = {addr_c_expr};"));
        self.push_return(ctx, return_addr);
        self.dispatch_call(ctx, format!("({local}) & 0xFFFFFFu"));
        self.resume(ctx, return_addr);
        self.goto(ctx, return_addr);
    }

    fn jump_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str) {
        ctx.emit(format!("c->pc = ({addr_c_expr}) & 0xFFFFFFu;"));
        ctx.emit(format!("c->jump_from = 0x{:06X}u;", ctx.insn().addr));
        ctx.emit("c->jump_kind = 'j';");
        ctx.emit("__attribute__((musttail)) return m68k_jump(c);");
    }

    fn ret(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str) {
        ctx.emit(format!("c->pc = ({addr_c_expr});"));
        ctx.emit("return;");
    }

    fn trap(&mut self, ctx: &mut Ctx<'_>, reason: &str) {
        ctx.emit(format!(
            "m68k_trap(c, 0x{}u, \"{}\");",
            hex06(ctx.insn().addr),
            c_string(reason)
        ));
    }

    fn fallthrough(&mut self, ctx: &mut Ctx<'_>) {
        let insn = ctx.insn();
        let target = mask(insn.addr + i64::from(insn.length));
        if Some(target) == self.following(insn.addr) {
            return;
        }
        self.jump(ctx, target);
    }
}

/// The C text of one translated function body, without its name so that it
/// can be written under its game name or its record-all name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionBody {
    comment: String,
    rest: String,
}

impl FunctionBody {
    /// Appends the body named `name` to `out`, every line ending in `\n`.
    pub fn write_named(&self, name: &str, out: &mut String) {
        out.push_str(&self.comment);
        out.push_str("\nvoid ");
        out.push_str(name);
        out.push_str("(struct cpu *c)\n");
        out.push_str(&self.rest);
    }
}

/// A translated body with what translating it counted and priced, to be
/// handed to [`Program::account`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedBody {
    /// The C text.
    pub body: FunctionBody,
    /// Counters of this body alone.
    pub stats: ProgramStats,
    /// The cost of every instruction, in body order.
    pub costs: Vec<(i64, InstructionCost)>,
}

/// The whole translated program (`Program`): the analysis, the replacements
/// by entry, and the logical program-counter high byte of each RAM segment.
#[derive(Clone)]
pub struct Program {
    analysis: Analysis,
    pc_highs: BTreeMap<i64, i64>,
    replacements: BTreeMap<i64, String>,
    external_wrappers: BTreeSet<i64>,
    entries: Vec<i64>,
    costs: BTreeMap<i64, InstructionCost>,
    stats: ProgramStats,
}

impl Program {
    /// The program of `analysis`, with the hand-written `replacements`
    /// (entry to C symbol; entries are masked, a later duplicate wins) and
    /// the `pc_highs` of RAM segments (segment base to high byte).
    pub fn new(
        analysis: Analysis,
        replacements: impl IntoIterator<Item = (i64, String)>,
        pc_highs: BTreeMap<i64, i64>,
    ) -> Program {
        let replacements: BTreeMap<i64, String> = replacements
            .into_iter()
            .map(|(addr, symbol)| (mask(addr), symbol))
            .collect();
        let external_wrappers: BTreeSet<i64> = replacements
            .keys()
            .copied()
            .filter(|addr| !analysis.functions.contains_key(addr))
            .collect();
        let mut entries: Vec<i64> = analysis.functions.keys().copied().collect();
        entries.extend(external_wrappers.iter().copied());
        entries.sort_unstable();
        entries.dedup();
        Program {
            analysis,
            pc_highs,
            replacements,
            external_wrappers,
            entries,
            costs: BTreeMap::new(),
            stats: ProgramStats::default(),
        }
    }

    /// The analysis the program was built from.
    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    /// Every analysed function by entry, in the analysis's order.
    pub fn functions(&self) -> &IndexMap<i64, Function> {
        &self.analysis.functions
    }

    /// The replacement symbol of every replaced entry.
    pub fn replacements(&self) -> &BTreeMap<i64, String> {
        &self.replacements
    }

    /// The counters of every body accounted so far.
    pub fn stats(&self) -> &ProgramStats {
        &self.stats
    }

    /// The cost of every instruction accounted so far, by address.
    pub fn costs(&self) -> &BTreeMap<i64, InstructionCost> {
        &self.costs
    }

    /// Every function-table entry, sorted (`entries()`): the analysed
    /// functions and the replacements outside the image.
    pub fn entries(&self) -> &[i64] {
        &self.entries
    }

    /// Whether `addr` is a function-table entry.
    pub fn is_entry(&self, addr: i64) -> bool {
        self.entries.binary_search(&addr).is_ok()
    }

    /// Whether a transfer to `target` reaches a translated function or an
    /// external wrapper.
    pub fn is_translated(&self, target: i64) -> bool {
        self.analysis.functions.contains_key(&target) || self.external_wrappers.contains(&target)
    }

    /// The high byte of the logical program counter at `addr` (`pc_high_of`):
    /// 0 outside RAM segments.
    pub fn pc_high_of(&self, addr: i64) -> i64 {
        match self.analysis.image.segment_of(addr) {
            Some(segment) if segment.base != 0 => self
                .pc_highs
                .get(&i64::from(segment.base))
                .copied()
                .unwrap_or(0),
            Some(_) | None => 0,
        }
    }

    /// The 32-bit program counter the 68000 holds at `addr` (`logical_pc`).
    pub fn logical_pc(&self, addr: i64) -> i64 {
        (addr & 0xFF_FFFF) | (self.pc_high_of(addr) << 24)
    }

    /// The C name of the body at `entry` (`name_of`): `orig_XXXXXX` for a
    /// replaced function, `fn_XXXXXX` otherwise.
    pub fn name_of(&self, entry: i64) -> String {
        if self.replacements.contains_key(&entry) {
            format!("orig_{}", hex06(entry))
        } else {
            format!("fn_{}", hex06(entry))
        }
    }

    /// The RAM segments `function` has instructions in, as indices into the
    /// image's segments, in first-instruction order (`segments_of`).
    pub fn segments_of(&self, function: &Function) -> Vec<usize> {
        let image = &self.analysis.image;
        let mut found = Vec::new();
        for &addr in function.insns.keys() {
            let Some(index) = image.segment_index_of(addr) else {
                continue;
            };
            if image.segments[index].base != 0 && !found.contains(&index) {
                found.push(index);
            }
        }
        found
    }

    /// The image segment at `index`.
    pub fn segment(&self, index: usize) -> &Segment {
        &self.analysis.image.segments[index]
    }

    fn segment_guard(&self, function: &Function, segment: &Segment) -> String {
        let text = format!(
            "RAM code differs from the translated segment {}",
            segment.name
        );
        format!(
            "  if (memcmp(&ram[(0x{:06X}) & 0xFFFF], {}, {}u) != 0) m68k_trap(c, 0x{}u, \"{}\");",
            segment.base,
            segment_array_name(segment),
            segment.len(),
            hex06(function.entry),
            c_string(&text)
        )
    }

    fn instruction_block(
        &self,
        function: &Function,
        insn: &Insn,
        stats: &mut ProgramStats,
        costs: &mut Vec<(i64, InstructionCost)>,
    ) -> Result<Vec<String>, TranslateError> {
        let address = insn.addr;
        let cost = i64::from(base_cost(insn)?) * 7;
        let prefix = format!(
            "  L_{}: INSN(0x{:08X}, {cost})",
            hex06(address),
            self.logical_pc(address)
        );
        stats.instructions += 1;
        let emitted = if supported(insn) {
            let mut flow = ProgramFlow::new(self, function, stats);
            match emit_insn(insn, &mut flow) {
                Ok(lines) => Some(lines),
                Err(EmitError::Unsupported(_)) => None,
                Err(error @ EmitError::Malformed { .. }) => return Err(error.into()),
            }
        } else {
            None
        };
        let mut lines = match emitted {
            Some(lines) => lines,
            None => {
                *stats.untranslated.entry(insn.op.name()).or_default() += 1;
                let reason = c_string(&format!("untranslated: {}", format_insn(insn)));
                vec![
                    "{".to_string(),
                    format!("  m68k_trap(c, 0x{}u, \"{reason}\");", hex06(address)),
                    "}".to_string(),
                ]
            }
        };
        lines[0] = format!("{prefix} {}", lines[0]);
        let extra = lines.iter().any(|line| line.contains("c->pending += "));
        let bound = if extra {
            extra_max_cycles(insn)
        } else {
            Some(0)
        };
        costs.push((
            address,
            InstructionCost {
                cost,
                extra,
                max_extra: bound.map(|bound| bound * 7),
            },
        ));
        Ok(lines.into_iter().map(|line| format!("  {line}")).collect())
    }

    fn require_continuation(
        insn: &Insn,
        next_addr: Option<i64>,
        block: &[String],
    ) -> Result<(), TranslateError> {
        use m68k_core::Flow as Control;
        let expected = match insn.flow {
            Control::Next | Control::Call | Control::Callind | Control::Cond => {
                Some(mask(insn.addr + i64::from(insn.length)))
            }
            Control::Jump => Some(masked_target(insn)?),
            Control::Jumpind
            | Control::Ret
            | Control::Rte
            | Control::Trap
            | Control::Stop
            | Control::Illegal => None,
        };
        if next_addr == expected {
            return Ok(());
        }
        let last = match block.len() {
            0 | 1 => "",
            length => strip(&block[length - 2]),
        };
        if TERMINAL_PREFIXES
            .iter()
            .any(|prefix| last.starts_with(prefix))
        {
            return Ok(());
        }
        Err(TranslateError::new(
            ErrorKind::RuntimeError,
            format!(
                "instruction {} ends with {} and falls through to {} instead of {}",
                hex06(insn.addr),
                repr_str(last),
                next_addr.map_or_else(|| "the end".to_string(), hex06),
                expected.map_or_else(|| "a transfer".to_string(), hex06)
            ),
        ))
    }

    /// Translates `function` (`function_body`), named by [`Program::name_of`].
    ///
    /// The counters and costs come back in the result rather than in the
    /// program, so bodies can be translated in parallel; hand them to
    /// [`Program::account`] in entry order.
    ///
    /// # Errors
    ///
    /// An `IndexError` for a function without instructions, the errors of
    /// `base_cost` for a malformed instruction, and a `RuntimeError` when an
    /// instruction falls through to a place its block does not lead to.
    pub fn function_body(&self, function: &Function) -> Result<TranslatedBody, TranslateError> {
        let insns: Vec<&Insn> = function.insns.values().collect();
        let (Some(first), Some(last)) = (insns.first(), insns.last()) else {
            return Err(TranslateError::new(
                ErrorKind::IndexError,
                "list index out of range",
            ));
        };
        let comment = format!(
            "/* {}-{:06X} */",
            hex06(function.entry),
            mask(last.addr + i64::from(last.length))
        );
        let mut rest = String::from("{\n");
        let calls = insns
            .iter()
            .any(|insn| matches!(insn.flow, m68k_core::Flow::Call | m68k_core::Flow::Callind));
        if calls {
            rest.push_str("  uint32_t return_slot;\n");
        }
        for index in self.segments_of(function) {
            rest.push_str(&self.segment_guard(function, self.segment(index)));
            rest.push('\n');
        }
        if first.addr != function.entry {
            rest.push_str(&format!("  goto L_{};\n", hex06(function.entry)));
        }
        let mut stats = ProgramStats::default();
        let mut costs = Vec::with_capacity(insns.len());
        for (index, insn) in insns.iter().enumerate() {
            let block = self.instruction_block(function, insn, &mut stats, &mut costs)?;
            let next_addr = insns.get(index + 1).map(|next| next.addr);
            Self::require_continuation(insn, next_addr, &block)?;
            for line in &block {
                rest.push_str(line);
                rest.push('\n');
            }
        }
        rest.push_str("}\n\n");
        Ok(TranslatedBody {
            body: FunctionBody { comment, rest },
            stats,
            costs,
        })
    }

    /// Adds the counters and costs of a translated body to the program's,
    /// as Python's `_instruction_block` does while it translates: a later
    /// cost of a shared instruction replaces the earlier one.
    pub fn account(&mut self, stats: &ProgramStats, costs: &[(i64, InstructionCost)]) {
        self.stats.merge(stats);
        self.costs.extend(costs.iter().copied());
    }

    /// The game wrapper of a replaced function (`game_wrapper_code`), which
    /// tail-calls the replacement symbol; empty for other entries.
    pub fn game_wrapper_code(&self, entry: i64) -> String {
        match self.replacements.get(&entry) {
            Some(symbol) => format!(
                "void fn_{}(struct cpu *c) {{ __attribute__((musttail)) return {symbol}(c); }}\n\n",
                hex06(entry)
            ),
            None => String::new(),
        }
    }

    /// The record-all wrapper of `entry` (`record_wrapper_code`), which
    /// reports entry and exit around the original body.
    pub fn record_wrapper_code(&self, entry: i64) -> String {
        let name = hex06(entry);
        let address = hex06(mask(entry));
        format!(
            "void fn_{name}(struct cpu *c)\n{{\n  m68k_record_enter(0x{address}u, c);\n  \
             orig_{name}(c);\n  m68k_record_leave(0x{address}u, c);\n}}\n\n"
        )
    }

    /// The wrapper of a replacement outside the image
    /// (`external_wrapper_code`), which tail-calls `symbol`.
    pub fn external_wrapper_code(&self, entry: i64, symbol: &str) -> String {
        let name = hex06(entry);
        format!(
            "/* {name} */\nvoid fn_{name}(struct cpu *c) {{ __attribute__((musttail)) return {symbol}(c); }}\n\n"
        )
    }

    /// The prototype lines of `gen.h` (`prototypes`): the replacement
    /// symbols, then every entry; `record_all` declares every original body.
    pub fn prototypes(&self, record_all: bool) -> Vec<String> {
        let mut lines = Vec::with_capacity(self.replacements.len() + 2 * self.entries.len() + 1);
        let mut declared = BTreeSet::new();
        for symbol in self.replacements.values() {
            if declared.insert(symbol.as_str()) {
                lines.push(format!("extern void {symbol}(struct cpu *c);"));
            }
        }
        if !declared.is_empty() {
            lines.push(String::new());
        }
        for &entry in &self.entries {
            let name = hex06(entry);
            if self.analysis.functions.contains_key(&entry)
                && (record_all || self.replacements.contains_key(&entry))
            {
                lines.push(format!("void orig_{name}(struct cpu *c);"));
            }
            lines.push(format!("void fn_{name}(struct cpu *c);"));
        }
        lines
    }
}

/// The C array of the expected bytes of `segment` (`segment_array_name`).
pub fn segment_array_name(segment: &Segment) -> String {
    format!("seg_{:06X}_expected", segment.base)
}

#[cfg(test)]
pub(crate) mod tests {
    use m68k_core::{Image, decode};

    use super::*;

    pub(crate) fn rom_with(code: &[(usize, &[u16])]) -> Image {
        let mut rom = vec![0u8; 0x1000];
        rom[0..4].copy_from_slice(&0x00FF_FE00u32.to_be_bytes());
        for vector in (4..0x100).step_by(4) {
            rom[vector..vector + 4].copy_from_slice(&0x200u32.to_be_bytes());
        }
        for &(start, words) in code {
            for (index, word) in words.iter().enumerate() {
                let at = start + 2 * index;
                rom[at..at + 2].copy_from_slice(&word.to_be_bytes());
            }
        }
        Image::from_rom(&rom).expect("a 4 KiB ROM fits")
    }

    pub(crate) fn program_of(image: Image, replacements: &[(i64, &str)]) -> Program {
        let analysis = m68k_analysis::analyze(image, None).expect("no database to fail");
        Program::new(
            analysis,
            replacements
                .iter()
                .map(|&(addr, symbol)| (addr, symbol.to_string())),
            BTreeMap::new(),
        )
    }

    fn insn(words: &[u16]) -> Insn {
        let bytes: Vec<u8> = words
            .iter()
            .flat_map(|word| word.to_be_bytes())
            .chain([0; 8])
            .collect();
        decode(&bytes, 0)
    }

    #[test]
    fn extra_bounds_follow_the_python_rules() {
        let short_branch = insn(&[0x6604]);
        let word_branch = insn(&[0x6600, 0x0010]);
        let shift_by_register = insn(&[0xE268]);
        let shift_by_three = insn(&[0xE648]);
        let movem = insn(&[0x48E7, 0xC0C0]);
        let nop = insn(&[0x4E71]);

        let bounds = [
            extra_max_cycles(&short_branch),
            extra_max_cycles(&word_branch),
            extra_max_cycles(&shift_by_register),
            extra_max_cycles(&shift_by_three),
            extra_max_cycles(&movem),
            extra_max_cycles(&nop),
        ];

        assert_eq!(
            bounds,
            [Some(0), Some(2), Some(126), Some(6), Some(32), None]
        );
    }

    #[test]
    fn hardware_access_classifies_operands() {
        let to_vdp = insn(&[0x33FC, 0x1234, 0x00C0, 0x0004]);
        let indirect = insn(&[0x3010]);
        let lea_vdp = insn(&[0x41F9, 0x00C0, 0x0000]);
        let register = insn(&[0x3001]);

        assert_eq!(hardware_access(&to_vdp), HardwareAccess::Yes);
        assert_eq!(hardware_address(&to_vdp), Some(0xC0_0004));
        assert_eq!(hardware_access(&indirect), HardwareAccess::Unknown);
        assert_eq!(hardware_access(&lea_vdp), HardwareAccess::No);
        assert_eq!(hardware_address(&lea_vdp), None);
        assert_eq!(hardware_access(&register).name(), "no");
    }

    #[test]
    fn sr_writers_are_listed() {
        assert!(writes_sr(&insn(&[0x46FC, 0x2700])));
        assert!(writes_sr(&insn(&[0x4E73])));
        assert!(!writes_sr(&insn(&[0x44FC, 0x0000])));
    }

    #[test]
    fn c_strings_escape_quotes_and_backslashes() {
        assert_eq!(c_string(r#"a "b" \c"#), r#"a \"b\" \\c"#);
    }

    #[test]
    fn stats_merge_adds_counts() {
        let mut total = ProgramStats::default();
        let mut part = ProgramStats {
            instructions: 3,
            tail_calls: 1,
            jump_calls: 2,
            ..ProgramStats::default()
        };
        part.untranslated.insert("stop", 1);

        total.merge(&part);
        total.merge(&part);

        assert_eq!(total.instructions, 6);
        assert_eq!(total.untranslated["stop"], 2);
        assert_eq!((total.tail_calls, total.jump_calls), (2, 4));
    }

    #[test]
    fn bodies_use_labels_tail_calls_and_dispatch() {
        // 0200: bsr.w 0210; 0204: beq.s 020C; 0206: jmp $F000; 020C: bra.s 0210; 0210: rts
        let image = rom_with(&[(
            0x200,
            &[
                0x6100, 0x000E, 0x6706, 0x4EF9, 0x0000, 0xF000, 0x6002, 0x4E71, 0x4E75,
            ],
        )]);
        let program = program_of(image, &[]);
        let function = program
            .functions()
            .get(&0x200)
            .expect("a function at 0x200");

        let translated = program.function_body(function).expect("a valid body");
        let mut text = String::new();
        translated.body.write_named("fn_000200", &mut text);

        assert!(text.starts_with("/* 000200-00020E */\nvoid fn_000200(struct cpu *c)\n{\n"));
        assert!(text.contains("\n  uint32_t return_slot;\n"));
        assert!(text.contains("\n    L_000204: INSN(0x00000204, "));
        assert!(text.contains("fn_000210(c);"));
        assert!(text.contains(") goto L_00020C;"));
        assert!(text.contains("c->pc = 0x0000F000u;"));
        assert!(text.contains("c->jump_kind = 'j';"));
        assert!(text.contains("__attribute__((musttail)) return fn_000210(c);"));
        assert!(text.ends_with("}\n\n"));
        assert_eq!(translated.stats.instructions, 4);
        assert_eq!(
            (translated.stats.tail_calls, translated.stats.jump_calls),
            (1, 0)
        );
        assert_eq!(translated.costs.len(), 4);
    }

    #[test]
    fn replaced_bodies_are_renamed_and_wrapped() {
        let image = rom_with(&[(0x200, &[0x4E75])]);
        let program = program_of(image, &[(0x200, "hand_000200"), (0xFF_0000, "ram_FF0000")]);

        let prototypes = program.prototypes(false);

        assert_eq!(program.name_of(0x200), "orig_000200");
        assert_eq!(program.entries(), &[0x200, 0xFF_0000]);
        assert_eq!(
            prototypes,
            [
                "extern void hand_000200(struct cpu *c);",
                "extern void ram_FF0000(struct cpu *c);",
                "",
                "void orig_000200(struct cpu *c);",
                "void fn_000200(struct cpu *c);",
                "void fn_FF0000(struct cpu *c);",
            ]
        );
        assert_eq!(
            program.game_wrapper_code(0x200),
            "void fn_000200(struct cpu *c) { __attribute__((musttail)) return hand_000200(c); }\n\n"
        );
        assert!(
            program
                .external_wrapper_code(0xFF_0000, "ram_FF0000")
                .starts_with("/* FF0000 */\n")
        );
        assert!(
            program
                .record_wrapper_code(0x200)
                .contains("  m68k_record_enter(0x000200u, c);\n  orig_000200(c);\n")
        );
    }

    #[test]
    fn continuation_mismatch_is_a_runtime_error() {
        let nop = insn(&[0x4E71]);
        let block = vec!["{".to_string(), "  x = 1;".to_string(), "}".to_string()];

        let error = Program::require_continuation(&nop, Some(0x10), &block)
            .expect_err("a nop does not reach 0x10");
        let terminal = vec!["{".to_string(), "  return;".to_string(), "}".to_string()];

        assert_eq!(error.kind(), ErrorKind::RuntimeError);
        assert_eq!(
            error.message(),
            "instruction 000000 ends with 'x = 1;' and falls through to 000010 instead of 000002"
        );
        assert!(Program::require_continuation(&nop, Some(0x10), &terminal).is_ok());
        assert!(Program::require_continuation(&nop, Some(2), &block).is_ok());
    }

    #[test]
    fn logical_pc_uses_the_segment_high_byte() {
        let mut image = rom_with(&[(0x200, &[0x4E75])]);
        image
            .add_segment(0xFF_9000, &[0x4E, 0x71, 0x4E, 0x75], "ram")
            .expect("the segment fits");
        let analysis = m68k_analysis::analyze(image, None).expect("no database to fail");
        let program = Program::new(analysis, [], BTreeMap::from([(0xFF_9000, 0xFF)]));

        assert_eq!(program.logical_pc(0xFF_9002), 0xFFFF_9002);
        assert_eq!(program.logical_pc(0x200), 0x200);
        assert_eq!(program.pc_high_of(0x50_0000), 0);
    }

    #[test]
    fn missing_targets_fail_like_python() {
        let mut jump = insn(&[0x4E71]);
        jump.target = None;

        let error = masked_target(&jump).expect_err("no target");

        assert_eq!(error.kind(), ErrorKind::TypeError);
    }
}
