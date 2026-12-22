//! What the callers of a function leave in a register that counts one of its loops.

use std::collections::BTreeSet;

use ristar_translator::{Flow, Op};

use super::calls::Code;
use super::leaf::{Leaf, immediate_load, writes_data_register};

const MOST_VALUES: usize = 16;

/// The data registers that count a loop from a value the caller passes, each with its loops.
pub fn passed_counters(leaf: &Leaf) -> Vec<(u8, Vec<usize>)> {
    let mut found: Vec<(u8, Vec<usize>)> = Vec::new();
    for register in 0..8 {
        let loops = leaf.loops.iter().enumerate();
        let passed = loops.filter(|&(_, &(head, back))| {
            let insn = &leaf.insns[&back];
            insn.op == Op::Dbcc
                && insn.dst.is_some_and(|operand| operand.reg == register)
                && comes_from_caller(leaf, head, back, register)
        });
        let passed: Vec<usize> = passed.map(|(index, _)| index).collect();
        if !passed.is_empty() {
            found.push((register, passed));
        }
    }
    found
}

fn comes_from_caller(leaf: &Leaf, head: i64, back: i64, register: u8) -> bool {
    let body = leaf.loop_body(head, back);
    let mut work: Vec<i64> = leaf
        .predecessors(head)
        .filter(|from| !body.contains(from))
        .collect();
    if head == leaf.entry {
        work.push(head);
    }
    let mut seen = BTreeSet::new();
    while let Some(address) = work.pop() {
        if !seen.insert(address) {
            continue;
        }
        let insn = &leaf.insns[&address];
        let adjusts = matches!(insn.op, Op::Dbcc | Op::Addq | Op::Subq);
        if writes_data_register(insn, register) && !adjusts {
            return false;
        }
        work.extend(leaf.predecessors(address));
    }
    seen.contains(&leaf.entry)
}

/// The low words the callers of a function pass in `register`, and why there may be others.
#[derive(Default)]
pub struct Passed {
    pub values: BTreeSet<u16>,
    pub unknown: Vec<String>,
}

pub fn passed_values(code: &Code, rom: &[u8], entry: i64, register: u8) -> Passed {
    let mut passed = Passed::default();
    let callers: Vec<(i64, i64)> = code
        .callers(entry)
        .into_iter()
        .filter(|&(caller, _)| caller != entry)
        .collect();
    if callers.is_empty() {
        passed
            .unknown
            .push(format!("the call graph records no caller of {entry:06X}"));
    }
    for (place, form) in stray_references(code, rom, entry) {
        passed.unknown.push(format!(
            "{form} naming {entry:06X} at {place:06X} lies outside every analysed function"
        ));
    }
    for (caller, site) in callers {
        let caller = Leaf::new(caller, &code.functions[&caller]);
        passed.look_before(&caller, site, register);
    }
    if passed.values.len() > MOST_VALUES {
        passed.unknown.push(format!(
            "the callers load {} values, more than {MOST_VALUES}",
            passed.values.len()
        ));
    }
    passed
}

impl Passed {
    fn look_before(&mut self, caller: &Leaf, site: i64, register: u8) {
        let mut work: Vec<i64> = caller.predecessors(site).collect();
        if work.is_empty() {
            self.unknown.push(format!(
                "nothing in {:06X} runs before {site:06X}",
                caller.entry
            ));
        }
        let mut seen = BTreeSet::new();
        while let Some(address) = work.pop() {
            if !seen.insert(address) {
                continue;
            }
            let insn = &caller.insns[&address];
            if let Some(value) = immediate_load(insn, register) {
                self.values.insert(value);
                continue;
            }
            if writes_data_register(insn, register) {
                self.unknown
                    .push(format!("{address:06X} writes it with {}", insn.op.name()));
                continue;
            }
            if matches!(insn.flow, Flow::Call | Flow::Callind) {
                self.unknown.push(format!(
                    "the call at {address:06X}, before {site:06X}, may change it"
                ));
                continue;
            }
            let before = work.len();
            work.extend(caller.predecessors(address));
            if address == caller.entry {
                self.unknown
                    .push(format!("{:06X} passes on its own caller's", caller.entry));
            } else if work.len() == before {
                self.unknown.push(format!(
                    "nothing in {:06X} is known to reach {address:06X}",
                    caller.entry
                ));
            }
        }
    }
}

/// Words outside every analysed instruction that may name `entry`.
fn stray_references(code: &Code, rom: &[u8], entry: i64) -> Vec<(i64, &'static str)> {
    let word = |place: usize| {
        rom.get(place..place + 2)
            .map_or(0, |bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let mut found = Vec::new();
    for place in (0..rom.len().saturating_sub(3)).step_by(2) {
        let (opcode, extension) = (word(place), word(place + 2));
        let is_lea = |mode: u16| opcode & 0xF1FF == 0x41C0 | mode;
        let short = matches!(opcode, 0x4EB8 | 0x4EF8 | 0x4878) || is_lea(0x38);
        let relative =
            matches!(opcode, 0x4EBA | 0x4EFA | 0x487A) || is_lea(0x3A) || opcode & 0xF0F8 == 0x50C8;
        let distance = match (opcode & 0xF000 == 0x6000, opcode as u8) {
            (true, 0) => Some(extension.cast_signed()),
            (true, short) if short != 0xFF => Some(short.cast_signed().into()),
            _ => relative.then_some(extension.cast_signed()),
        };
        let form = if i64::from(opcode) << 16 | i64::from(extension) == entry {
            "a 32-bit word"
        } else if short && entry < 0x8000 && i64::from(extension) == entry {
            "an abs.w reference"
        } else if distance.is_some_and(|distance| place as i64 + 2 + i64::from(distance) == entry) {
            "a pc-relative reference"
        } else {
            continue;
        };
        if !code.is_instruction_byte(place as i64) {
            found.push((place as i64, form));
        }
    }
    found
}
