//! Who calls or jumps to whom, and what a caller may count on afterwards.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use anyhow::Result;
use ristar_translator::{
    CallTarget, Database, EA, Exit, ExitKind, Insn, Mode, Op, Program, content_lines, parse_hex,
};

use super::tables;

/// The decoder job: the vertical interrupt saves and restores its registers behind its back.
const DECODER_JOB: i64 = 0x00_4BBE;
const DECODER_JOB_CODE: Range<i64> = 0x00_49CC..0x00_4CA6;

pub struct Function<'a> {
    pub ram: bool,
    pub insns: &'a BTreeMap<i64, Insn>,
    pub successors: BTreeMap<i64, Vec<i64>>,
    /// The function each call site calls, or none for a call through a pointer.
    pub calls: BTreeMap<i64, Option<i64>>,
    pub exits: BTreeMap<i64, Vec<Exit>>,
    /// Whether it leaves with the stack as it found it, to the return address it was given.
    pub returns_plainly: bool,
}

pub struct Code<'a> {
    pub functions: BTreeMap<i64, Function<'a>>,
    /// Where the calls and jumps through a table go.
    pub targets: BTreeMap<i64, BTreeSet<i64>>,
    /// The calls and jumps through a pointer, which may go anywhere, and where they were seen to go.
    open: BTreeMap<i64, BTreeSet<i64>>,
    /// The instructions that call or jump to each function, or fall into it.
    callers: BTreeMap<i64, BTreeSet<(i64, i64)>>,
    instruction_bytes: BTreeSet<i64>,
    /// Functions that something other than a known call may enter.
    pub entered_from_anywhere: BTreeSet<i64>,
}

fn records(text: &str) -> impl Iterator<Item = Vec<&str>> {
    content_lines(text).map(|(_, line)| line.split_whitespace().collect())
}

impl Code<'_> {
    pub fn new<'a>(program: &'a Program, database: &Database) -> Result<Code<'a>> {
        let mut functions = BTreeMap::new();
        for (&entry, function) in program.functions() {
            let graph = program.function_graph(function)?;
            let mut exits: BTreeMap<i64, Vec<Exit>> = BTreeMap::new();
            for exit in graph.exits {
                exits.entry(exit.site).or_default().push(exit);
            }
            let calls = graph.calls.iter().map(|call| match call.target {
                CallTarget::Direct(target) => (call.site, Some(target)),
                CallTarget::Indirect => (call.site, None),
            });
            let edges = graph.edges.into_iter();
            let mut function = Function {
                ram: program.runs_from_ram(entry),
                insns: &function.insns,
                successors: edges
                    .map(|(from, to)| (from, to.into_iter().map(|(_, to)| to).collect()))
                    .collect(),
                calls: calls.collect(),
                exits,
                returns_plainly: false,
            };
            function.returns_plainly = !function.ram && function.keeps_its_stack(entry);
            functions.insert(entry, function);
        }
        let mut code = Code {
            functions,
            targets: BTreeMap::new(),
            open: BTreeMap::new(),
            callers: BTreeMap::new(),
            instruction_bytes: BTreeSet::new(),
            entered_from_anywhere: BTreeSet::new(),
        };
        code.read_targets(database)?;
        code.find_callers();
        tables::widen(&mut code, program);
        code.find_open_entries(program);
        Ok(code)
    }

    fn read_targets(&mut self, database: &Database) -> Result<()> {
        for record in records(&database.tables) {
            let [site, _, targets @ ..] = &record[..] else {
                continue;
            };
            let targets: Result<_, _> = targets.iter().map(|target| parse_hex(target)).collect();
            self.targets.insert(parse_hex(site)?, targets?);
        }
        for record in records(&database.indirect) {
            let [_, site, target] = record[..] else {
                continue;
            };
            let targets = self.open.entry(parse_hex(site)?).or_default();
            targets.insert(parse_hex(target)?);
        }
        Ok(())
    }

    fn find_callers(&mut self) {
        let mut found = Vec::new();
        for (&entry, function) in &self.functions {
            for insn in function.insns.values() {
                self.instruction_bytes
                    .extend(insn.addr..insn.addr + i64::from(insn.length));
            }
            let direct = function.calls.iter();
            found.extend(direct.filter_map(|(&site, &target)| Some((target?, entry, site))));
            for exit in function.exits.values().flatten() {
                let next = exit.site + i64::from(function.insns[&exit.site].length);
                if let Some(target) = exit.target {
                    let site = if target == next { target } else { exit.site };
                    found.push((target, entry, site));
                }
            }
            for &site in function.insns.keys() {
                found.push((site, entry, site));
                let through = [&self.targets, &self.open].map(|targets| targets.get(&site));
                let through = through.into_iter().flatten().flatten();
                found.extend(through.map(|&target| (target, entry, site)));
            }
        }
        for (target, caller, site) in found {
            if self.functions.contains_key(&target) {
                self.callers
                    .entry(target)
                    .or_default()
                    .insert((caller, site));
            }
        }
    }

    /// The functions that enter `entry`, each with the instruction that does; for a function that falls
    /// into it, that is `entry` itself.
    pub fn callers(&self, entry: i64) -> BTreeSet<(i64, i64)> {
        self.callers.get(&entry).cloned().unwrap_or_default()
    }

    pub fn is_instruction_byte(&self, place: i64) -> bool {
        self.instruction_bytes.contains(&place)
    }

    fn find_open_entries(&mut self, program: &Program) {
        let observed: BTreeSet<i64> = self.open.values().flatten().copied().collect();
        let taken = self.addresses_taken(program);
        let job = self.reachable(DECODER_JOB);
        let is_open = |entry: &i64, function: &Function| {
            let mut exits = function.exits.values().flatten();
            function.ram
                || taken.contains(entry)
                || observed.contains(entry)
                || job.contains(entry)
                || function.insns.range(DECODER_JOB_CODE).next().is_some()
                || exits.any(|exit| exit.kind == ExitKind::Return(Op::Rte))
                || !function.returns_plainly
        };
        let open = self.functions.iter();
        self.entered_from_anywhere = open
            .filter(|(entry, function)| is_open(entry, function))
            .map(|(&entry, _)| entry)
            .collect();
    }

    /// The functions whose address stands in data, or in an operand that is not a call or jump.
    fn addresses_taken(&self, program: &Program) -> BTreeSet<i64> {
        let mut instruction_bytes = BTreeSet::new();
        let mut taken = BTreeSet::new();
        let in_rom = self.functions.values().filter(|function| !function.ram);
        for insn in in_rom.flat_map(|function| function.insns.values()) {
            instruction_bytes.extend(insn.addr..insn.addr + i64::from(insn.length));
            let is_transfer = matches!(insn.op, Op::Jsr | Op::Jmp);
            for operand in operands(insn) {
                let is_address = matches!(operand.mode, Mode::Absw | Mode::Absl | Mode::Pcdisp);
                if (is_address && !is_transfer) || operand.mode == Mode::Imm {
                    taken.insert(i64::from(operand.value & 0xFF_FFFF));
                }
            }
        }
        for segment in &program.image().segments {
            for (index, bytes) in segment.data.windows(4).enumerate().step_by(2) {
                let place = i64::from(segment.base) + index as i64;
                let in_code = |place| instruction_bytes.contains(&place);
                if !in_code(place) && !in_code(place + 2) {
                    taken.insert(
                        bytes
                            .iter()
                            .fold(0, |value, &byte| value << 8 | i64::from(byte)),
                    );
                }
            }
        }
        taken
    }

    fn reachable(&self, root: i64) -> BTreeSet<i64> {
        let mut seen = BTreeSet::new();
        let mut work = vec![root];
        while let Some(entry) = work.pop() {
            let Some(function) = self.functions.get(&entry) else {
                continue;
            };
            if !seen.insert(entry) {
                continue;
            }
            for (&site, &call) in &function.calls {
                work.extend(self.callees(site, call));
            }
            for exit in function.exits.values().flatten() {
                work.extend(self.left_to(exit));
            }
        }
        seen
    }

    pub fn callees(&self, site: i64, call: Option<i64>) -> Vec<i64> {
        call.map_or_else(|| self.table_targets(site), |target| vec![target])
    }

    /// The functions that `exit` continues in.
    pub fn left_to(&self, exit: &Exit) -> Vec<i64> {
        match (exit.kind, exit.target) {
            (_, Some(target)) => vec![target],
            (ExitKind::Jump, None) => self.table_targets(exit.site),
            _ => Vec::new(),
        }
    }

    fn table_targets(&self, site: i64) -> Vec<i64> {
        self.targets
            .get(&site)
            .into_iter()
            .flatten()
            .copied()
            .collect()
    }

    pub fn may_go_anywhere(&self, site: i64) -> bool {
        self.open.contains_key(&site) || self.table_targets(site).is_empty()
    }

    pub fn returns_plainly(&self, entry: i64) -> bool {
        self.functions
            .get(&entry)
            .is_some_and(|function| function.returns_plainly)
    }
}

pub fn operands(insn: &Insn) -> impl Iterator<Item = &EA> {
    insn.src.iter().chain(&insn.dst)
}

impl Function<'_> {
    fn keeps_its_stack(&self, entry: i64) -> bool {
        let mut depths = BTreeMap::from([(entry, 0)]);
        let mut work = vec![entry];
        while let Some(address) = work.pop() {
            let depth = depths[&address];
            let Some(change) = stack_change(&self.insns[&address], depth) else {
                return false;
            };
            let after = depth + change;
            let leaves_unbalanced = |exit: &Exit| match exit.kind {
                ExitKind::Return(op) => op == Op::Rts && depth != 0,
                ExitKind::Tail | ExitKind::Jump => after != 0,
                ExitKind::Trap | ExitKind::Stop => false,
            };
            if self
                .exits
                .get(&address)
                .into_iter()
                .flatten()
                .any(leaves_unbalanced)
            {
                return false;
            }
            for &target in self.successors.get(&address).into_iter().flatten() {
                match depths.insert(target, after) {
                    None => work.push(target),
                    Some(known) if known != after => return false,
                    Some(_) => {}
                }
            }
        }
        true
    }
}

/// How far `insn` moves the stack pointer, or none when it does something else with the caller's stack.
fn stack_change(insn: &Insn, depth: i64) -> Option<i64> {
    let size = if insn.size == 0 {
        2
    } else {
        i64::from(insn.size)
    };
    if insn.op == Op::Movem {
        return movem_stack_change(insn, size);
    }
    let mut change = 0;
    for operand in operands(insn) {
        if operand.mode == Mode::Index && operand.xareg && operand.xreg == 7 {
            return None;
        }
        if operand.mode == Mode::Predec && operand.reg == 7 {
            change -= size.max(2);
        } else if operand.mode == Mode::Postinc && operand.reg == 7 {
            change += size.max(2);
        }
    }
    let only_reads = matches!(insn.op, Op::Cmp | Op::Cmpi | Op::Tst | Op::Btst);
    if let Some(written) = insn.dst.filter(|operand| operand.reg == 7 && !only_reads) {
        let lands_above = depth + i64::from(written.disp) >= 0;
        let is_fixed = matches!(written.mode, Mode::Ind | Mode::Disp);
        if written.mode == Mode::Index || (is_fixed && lands_above) {
            return None;
        }
    }
    if insn.op == Op::Pea {
        return Some(change - 4);
    }
    let is_stack_pointer = |operand: &EA| operand.mode == Mode::Areg && operand.reg == 7;
    if matches!(insn.op, Op::Link | Op::Unlk)
        || (matches!(insn.op, Op::Exg | Op::MoveUsp) && operands(insn).any(is_stack_pointer))
    {
        return None;
    }
    if !insn.dst.as_ref().is_some_and(is_stack_pointer) || insn.op == Op::Cmpa {
        return Some(change);
    }
    let source = insn.src.as_ref()?;
    if source.mode == Mode::Imm && matches!(insn.op, Op::Addq | Op::Adda) {
        return Some(change + i64::from(source.value as i32));
    }
    if source.mode == Mode::Imm && matches!(insn.op, Op::Subq | Op::Suba) {
        return Some(change - i64::from(source.value as i32));
    }
    (insn.op == Op::Lea && source.mode == Mode::Disp && source.reg == 7)
        .then_some(i64::from(source.disp))
}

fn movem_stack_change(insn: &Insn, size: i64) -> Option<i64> {
    let registers = insn.extra.regs.as_deref().unwrap_or_default();
    let stores = insn.extra.to_mem == Some(true);
    let memory = if stores { insn.dst } else { insn.src }?;
    let bytes = registers.len() as i64 * size;
    match (memory.mode, memory.reg) {
        (Mode::Predec, 7) => Some(-bytes),
        (Mode::Postinc, 7) => Some(bytes),
        (_, 7) if stores => None,
        _ => (stores || !registers.contains(&15)).then_some(0),
    }
}
