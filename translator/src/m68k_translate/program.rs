use crate::text::{Error, hex06};
use std::collections::{BTreeMap, BTreeSet};

use crate::functions::{Analysis, Function};
use crate::m68k_core::{Image, Insn, Mode, Op, Segment, base_cost};
use crate::m68k_emit::{CValue, Ctx, Flow, emit_insn, u32_literal};

pub const HARDWARE_START: i64 = 0xA0_0000;
pub const HARDWARE_END: i64 = 0xDF_FFFF;

const TERMINAL_PREFIXES: [&str; 4] = [
    "goto ",
    "return;",
    "__attribute__((musttail)) return",
    "m68k_trap(",
];

pub fn mask(addr: i64) -> i64 {
    i64::from(crate::m68k_core::mask(addr))
}

pub(crate) fn masked_target(insn: &Insn) -> Result<i64, Error> {
    insn.target
        .map(mask)
        .ok_or_else(|| Error::new("unsupported operand type(s) for &: 'NoneType' and 'int'"))
}

pub fn c_string(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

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
        Op::Illegal
        | Op::OriCcr
        | Op::OriSr
        | Op::Ori
        | Op::AndiCcr
        | Op::AndiSr
        | Op::Andi
        | Op::Subi
        | Op::Addi
        | Op::EoriCcr
        | Op::EoriSr
        | Op::Eori
        | Op::Cmpi
        | Op::Btst
        | Op::Movep
        | Op::Move
        | Op::Movea
        | Op::Chk
        | Op::Lea
        | Op::MoveFromSr
        | Op::MoveToCcr
        | Op::MoveToSr
        | Op::Negx
        | Op::Clr
        | Op::Neg
        | Op::Not
        | Op::Nbcd
        | Op::Swap
        | Op::Pea
        | Op::Ext
        | Op::Tst
        | Op::Tas
        | Op::Jsr
        | Op::Jmp
        | Op::Trap
        | Op::Link
        | Op::Unlk
        | Op::MoveUsp
        | Op::Reset
        | Op::Nop
        | Op::Stop
        | Op::Rte
        | Op::Rts
        | Op::Trapv
        | Op::Rtr
        | Op::Addq
        | Op::Subq
        | Op::Bra
        | Op::Bsr
        | Op::Moveq
        | Op::Or
        | Op::Sbcd
        | Op::Sub
        | Op::Suba
        | Op::Subx
        | Op::Cmp
        | Op::Cmpa
        | Op::Cmpm
        | Op::Eor
        | Op::And
        | Op::Abcd
        | Op::Exg
        | Op::Add
        | Op::Adda
        | Op::Addx => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HardwareAccess {
    Yes,
    No,
    Unknown,
}

impl HardwareAccess {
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

pub fn writes_sr(insn: &Insn) -> bool {
    matches!(
        insn.op,
        Op::MoveToSr | Op::OriSr | Op::AndiSr | Op::EoriSr | Op::Rte
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstructionCost {
    pub cost: i64,
    pub extra: bool,
    pub max_extra: Option<i64>,
}

pub struct ProgramFlow<'a> {
    program: &'a Program,
    function: &'a Function,
}

impl<'a> ProgramFlow<'a> {
    pub fn new(program: &'a Program, function: &'a Function) -> ProgramFlow<'a> {
        ProgramFlow { program, function }
    }

    fn following(&self, addr: i64) -> Option<i64> {
        self.function
            .insns
            .range(addr + 1..)
            .next()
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
        ctx.emit(format!(
            "while ((c->pc & 0xFFFFFFu) != {resume_pc}) {{ \
             if (m68k_slot_popped(c, return_slot) || !m68k_resume(c)) return; }}"
        ));
    }

    fn dispatch_call(&mut self, ctx: &mut Ctx<'_>, pc: &str) {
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
            self.dispatch_call(ctx, &u32_literal(target));
        }
        self.resume(ctx, return_addr);
        self.goto(ctx, return_addr);
    }

    fn call_indirect(&mut self, ctx: &mut Ctx<'_>, addr_c_expr: &str, return_addr: i64) {
        let local = ctx.new_local("target");
        ctx.emit(format!("uint32_t {local} = {addr_c_expr};"));
        self.push_return(ctx, return_addr);
        self.dispatch_call(ctx, &format!("({local}) & 0xFFFFFFu"));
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionBody {
    comment: String,
    rest: String,
}

impl FunctionBody {
    pub fn write_named(&self, name: &str, out: &mut String) {
        out.push_str(&self.comment);
        out.push_str("\nvoid ");
        out.push_str(name);
        out.push_str("(struct cpu *c)\n");
        out.push_str(&self.rest);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedBody {
    pub body: FunctionBody,
    pub costs: Vec<(i64, InstructionCost)>,
}

pub struct Program {
    analysis: Analysis,
    pc_highs: BTreeMap<i64, i64>,
    replacements: BTreeMap<i64, String>,
    external_wrappers: BTreeSet<i64>,
    entries: Vec<i64>,
    costs: BTreeMap<i64, InstructionCost>,
}

impl Program {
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
        }
    }

    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    pub fn image(&self) -> &Image {
        &self.analysis.image
    }

    pub fn runs_from_ram(&self, addr: i64) -> bool {
        let segment = self.image().segment_of(addr);
        segment.is_some_and(|segment| segment.base != 0)
    }

    pub fn functions(&self) -> &BTreeMap<i64, Function> {
        &self.analysis.functions
    }

    pub fn replacements(&self) -> &BTreeMap<i64, String> {
        &self.replacements
    }

    pub fn costs(&self) -> &BTreeMap<i64, InstructionCost> {
        &self.costs
    }

    pub fn entries(&self) -> &[i64] {
        &self.entries
    }

    pub fn is_entry(&self, addr: i64) -> bool {
        self.entries.binary_search(&addr).is_ok()
    }

    pub fn is_translated(&self, target: i64) -> bool {
        self.analysis.functions.contains_key(&target) || self.external_wrappers.contains(&target)
    }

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

    pub fn logical_pc(&self, addr: i64) -> i64 {
        (addr & 0xFF_FFFF) | (self.pc_high_of(addr) << 24)
    }

    pub fn name_of(&self, entry: i64) -> String {
        if self.replacements.contains_key(&entry) {
            format!("orig_{}", hex06(entry))
        } else {
            format!("fn_{}", hex06(entry))
        }
    }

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
        costs: &mut Vec<(i64, InstructionCost)>,
    ) -> Result<Vec<String>, Error> {
        let address = insn.addr;
        let cost = i64::from(base_cost(insn)?) * 7;
        let prefix = format!(
            "  L_{}: INSN(0x{:08X}, {cost})",
            hex06(address),
            self.logical_pc(address)
        );
        let mut lines = emit_insn(insn, &mut ProgramFlow::new(self, function))?;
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
    ) -> Result<(), Error> {
        use crate::m68k_core::Flow as Control;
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
            length => block[length - 2].trim(),
        };
        if TERMINAL_PREFIXES
            .iter()
            .any(|prefix| last.starts_with(prefix))
        {
            return Ok(());
        }
        Err(Error::new(format!(
            "instruction {} ends with {} and falls through to {} instead of {}",
            hex06(insn.addr),
            last,
            next_addr.map_or_else(|| "the end".to_string(), hex06),
            expected.map_or_else(|| "a transfer".to_string(), hex06)
        )))
    }

    pub fn function_body(&self, function: &Function) -> Result<TranslatedBody, Error> {
        let insns: Vec<&Insn> = function.insns.values().collect();
        let (Some(first), Some(last)) = (insns.first(), insns.last()) else {
            return Err(Error::new("a function has no instructions"));
        };
        let comment = format!(
            "/* {}-{:06X} */",
            hex06(function.entry),
            mask(last.addr + i64::from(last.length))
        );
        let mut rest = String::from("{\n");
        let calls = insns.iter().any(|insn| {
            matches!(
                insn.flow,
                crate::m68k_core::Flow::Call | crate::m68k_core::Flow::Callind
            )
        });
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
        let mut costs = Vec::with_capacity(insns.len());
        for (index, insn) in insns.iter().enumerate() {
            let block = self.instruction_block(function, insn, &mut costs)?;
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
            costs,
        })
    }

    pub fn account(&mut self, costs: &[(i64, InstructionCost)]) {
        self.costs.extend(costs.iter().copied());
    }

    pub fn game_wrapper_code(&self, entry: i64) -> String {
        match self.replacements.get(&entry) {
            Some(symbol) => format!(
                "void fn_{}(struct cpu *c) {{ __attribute__((musttail)) return {symbol}(c); }}\n\n",
                hex06(entry)
            ),
            None => String::new(),
        }
    }

    pub fn external_wrapper_code(&self, entry: i64, symbol: &str) -> String {
        let name = hex06(entry);
        format!(
            "/* {name} */\nvoid fn_{name}(struct cpu *c) {{ __attribute__((musttail)) return {symbol}(c); }}\n\n"
        )
    }

    pub fn prototypes(&self) -> Vec<String> {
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
                && self.replacements.contains_key(&entry)
            {
                lines.push(format!("void orig_{name}(struct cpu *c);"));
            }
            lines.push(format!("void fn_{name}(struct cpu *c);"));
        }
        lines
    }
}

pub fn segment_array_name(segment: &Segment) -> String {
    format!("seg_{:06X}_expected", segment.base)
}
