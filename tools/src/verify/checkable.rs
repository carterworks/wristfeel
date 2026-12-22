//! Which functions the harness can check: it runs one function alone, with ROM and RAM but no hardware.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use anyhow::Result;
use ristar_translator::{ExitKind, Insn, Mode, Op, content_lines, parse_hex};

use super::calls::{Code, operands};
use super::hardware::{Verdict, verdicts};
use super::leaf::Leaf;

const RAM_START: usize = 0xE0_0000;

pub struct Checkable<'a> {
    code: &'a Code<'a>,
    rom_size: usize,
    hardware: BTreeMap<i64, Verdict>,
    /// The functions that hold each instruction.
    owners: BTreeMap<i64, Vec<i64>>,
}

impl<'a> Checkable<'a> {
    pub fn new(code: &'a Code<'a>, rom_size: usize) -> Checkable<'a> {
        let mut owners: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for (&entry, function) in &code.functions {
            for &address in function.insns.keys() {
                owners.entry(address).or_default().push(entry);
            }
        }
        Checkable {
            code,
            rom_size,
            owners,
            hardware: verdicts(code),
        }
    }

    /// Why the harness cannot check `entry`: empty when it can.
    pub fn problems(&self, entry: i64) -> Vec<String> {
        let Some(function) = self.code.functions.get(&entry) else {
            return vec!["not a function in the analysis".to_string()];
        };
        let mut problems = Vec::new();
        let owners = function
            .insns
            .keys()
            .flat_map(|address| &self.owners[address]);
        let others = owners.collect::<BTreeSet<_>>().len() - 1;
        if others > 0 {
            problems.push(format!("shared by {others} other function(s)"));
        }
        if function.ram {
            problems.push("in a RAM segment".to_string());
        }
        if !function.calls.is_empty() {
            problems.push(format!("makes {} call(s)", function.calls.len()));
        }
        if function.exits.is_empty() {
            problems.push("has no exit".to_string());
        }
        for exit in function.exits.values().flatten() {
            match (exit.kind, exit.target) {
                (ExitKind::Tail | ExitKind::Return(Op::Rts), _) | (ExitKind::Jump, None) => {}
                (ExitKind::Jump, Some(target)) => problems.push(format!(
                    "exit {:06X} is a jump to {target:06X}, not an entry",
                    exit.site
                )),
                (ExitKind::Return(_) | ExitKind::Trap | ExitKind::Stop, _) => {
                    problems.push(format!("exit {:06X} is not rts", exit.site));
                }
            }
        }
        for insn in function.insns.values() {
            problems.extend(self.instruction_problems(insn));
        }
        let hardware = self.hardware[&entry].to_string();
        if let Some(why) = hardware.strip_prefix("yes:") {
            problems.push(format!("may access C00000-DFFFFF ({why})"));
        }
        problems
    }

    fn instruction_problems(&self, insn: &Insn) -> Vec<String> {
        let address = insn.addr;
        let mut problems = Vec::new();
        let writes_sr = matches!(
            insn.op,
            Op::MoveToSr | Op::OriSr | Op::AndiSr | Op::EoriSr | Op::Rte
        );
        if writes_sr || insn.op == Op::Reset {
            problems.push(format!("contains {}", insn.op.name()));
        }
        let place = |value: u32| (value & 0xFF_FFFF) as usize;
        for operand in operands(insn) {
            let place = place(operand.value);
            let is_absolute = matches!(
                operand.mode,
                Mode::Absw | Mode::Absl | Mode::Pcdisp | Mode::Pcindex
            );
            if is_absolute && (self.rom_size..RAM_START).contains(&place) {
                problems.push(format!(
                    "absolute address {place:06X} of {address:06X} is outside ROM/RAM"
                ));
            }
        }
        let only_reads = matches!(
            insn.op,
            Op::Cmp | Op::Cmpa | Op::Cmpi | Op::Cmpm | Op::Tst | Op::Btst
        );
        let written = insn
            .dst
            .filter(|operand| !only_reads && matches!(operand.mode, Mode::Absw | Mode::Absl));
        if let Some(operand) = written.filter(|operand| place(operand.value) < self.rom_size) {
            let place = place(operand.value);
            problems.push(format!("{address:06X} writes to ROM address {place:06X}"));
        }
        problems
    }

    /// Prints the functions that can be converted now, easiest first.
    pub fn print_next(&self, replacements: &str, most: usize) -> Result<()> {
        let done = sync_lists(replacements)?;
        let names = function_names()?;
        let open = self.code.functions.iter().filter(|(entry, function)| {
            function.calls.is_empty()
                && !done.contains_key(entry)
                && self.problems(**entry).is_empty()
        });
        let mut rows: Vec<_> = open
            .map(|(&entry, function)| {
                let insns = function.insns.values();
                let bytes: u32 = insns.clone().map(|insn| insn.length).sum();
                let memory = insns.flat_map(operands).filter(|operand| {
                    !matches!(
                        operand.mode,
                        Mode::Dreg | Mode::Areg | Mode::Imm | Mode::Pcdisp | Mode::Pcindex
                    )
                });
                let loops = Leaf::new(entry, function).loops.len();
                (function.insns.len(), loops, memory.count(), bytes, entry)
            })
            .collect();
        rows.sort_unstable();
        for (insns, loops, memory, bytes, entry) in rows.iter().take(most) {
            let name = names.get(entry).map_or("-", String::as_str);
            println!("{entry:06X} insns={insns} bytes={bytes} loops={loops} mem={memory} {name}");
        }
        println!(
            "{} of {} functions are hand-written; {} more can be verified now",
            done.len(),
            self.code.functions.len(),
            rows.len()
        );
        Ok(())
    }
}

/// The names in db/names/functions.txt.
pub fn function_names() -> Result<BTreeMap<i64, String>> {
    let text = fs::read_to_string("db/names/functions.txt")?;
    let rows = content_lines(&text).filter_map(|(_, line)| {
        let mut fields = line.split_whitespace();
        Some((fields.next()?, fields.next()?))
    });
    rows.map(|(entry, name)| Ok((parse_hex(entry)?, name.to_string())))
        .collect()
}

/// The sync points of each hand-written function, besides its entry.
pub fn sync_lists(replacements: &str) -> Result<BTreeMap<i64, Vec<i64>>> {
    let mut lists = BTreeMap::new();
    for (_, line) in content_lines(replacements) {
        let mut fields = line.split_whitespace();
        let entry = fields.next().unwrap_or_default();
        let Some(listed) = fields.find_map(|field| field.strip_prefix("sync=")) else {
            continue;
        };
        let points = listed.split(',').filter(|point| !point.is_empty());
        let points: Result<_, _> = points.map(parse_hex).collect();
        lists.insert(parse_hex(entry)?, points?);
    }
    Ok(lists)
}
