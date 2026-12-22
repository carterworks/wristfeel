//! Machine states worth trying on a function: built from the numbers it and its rewrite mention.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use ristar_translator::{EA, Insn, Mode, Op};

use super::leaf::Leaf;

const MOST_NUMBERS: usize = 512;
const MOST_STATES: usize = 16384;
const FIRST_RAM: u32 = 0xE0_0000;

/// Numbered as the harness has them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    DataLong,
    DataWord,
    DataByte,
    AddressLong,
    AddressInRam,
    AddressInRom,
    Flags,
    RamByte,
    RamWord,
    RamLong,
}

/// One thing a state fixes: a register, or the RAM at an offset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Constraint {
    pub place: Place,
    pub at: u32,
    pub value: u32,
}

pub type State = Vec<Constraint>;

fn mask(size: u8) -> u32 {
    u32::MAX >> (32 - 8 * u32::from(size))
}

fn in_ram(size: u8) -> Place {
    match size {
        1 => Place::RamByte,
        2 => Place::RamWord,
        _ => Place::RamLong,
    }
}

fn operand_size(insn: &Insn) -> u8 {
    if insn.size == 0 { 2 } else { insn.size }
}

/// The numbers to put where the original reads: its own, the rewrite's, and their neighbours.
pub fn numbers(leaf: &Leaf, tables: &[Vec<i64>], literals: &[u32], seed: u64) -> Vec<u32> {
    let mut found = BTreeSet::new();
    let mut around = |value: u32| {
        for center in [value, value.wrapping_neg()] {
            found.extend([center.wrapping_sub(1), center, center.wrapping_add(1)]);
        }
    };
    let telling = [
        0,
        1,
        2,
        3,
        0x7F,
        0x80,
        0xFF,
        0x100,
        0x7FFF,
        0x8000,
        0xFFFF,
        0x1_0000,
        0x7FFF_FFFF,
    ];
    telling.into_iter().for_each(&mut around);
    let mut exact = BTreeSet::new();
    for insn in leaf.insns.values() {
        let Some(source) = insn.src.filter(|operand| operand.mode == Mode::Imm) else {
            continue;
        };
        if matches!(insn.op, Op::Btst | Op::Bset | Op::Bclr | Op::Bchg) {
            let bit = 1 << (source.value & 31);
            exact.extend([bit, !bit, 1 << (source.value & 7)]);
            continue;
        }
        let bits = match insn.size {
            _ if insn.op == Op::Moveq => 8,
            1 => 8,
            2 => 16,
            _ => 32,
        };
        let value = source.value << (32 - bits);
        around(value >> (32 - bits));
        around((value.cast_signed() >> (32 - bits)).cast_unsigned());
        if matches!(
            insn.op,
            Op::Andi | Op::Ori | Op::Eori | Op::And | Op::Or | Op::Eor
        ) {
            exact.insert(!(value >> (32 - bits)));
        }
    }
    // A random word rarely picks an entry of a jump table, and every entry must be reached.
    for targets in tables {
        exact.extend((0..4 * targets.len() as u32).flat_map(|index| [index, 0x80 | index]));
    }
    let own: BTreeSet<u32> = literals
        .iter()
        .flat_map(|value| [value.wrapping_sub(1), *value, value.wrapping_add(1)])
        .collect();
    found.extend(exact);
    let rest: Vec<u32> = found.difference(&own).copied().collect();
    let picked = sample(rest.len(), MOST_NUMBERS.saturating_sub(own.len()), seed);
    let mut numbers: Vec<u32> = own.into_iter().take(MOST_NUMBERS).collect();
    numbers.extend(picked.into_iter().map(|index| rest[index]));
    numbers.sort_unstable();
    numbers
}

/// All of `total` things, or `most` of them picked at random.
fn sample(total: usize, most: usize, seed: u64) -> Vec<usize> {
    if total <= most {
        return (0..total).collect();
    }
    let mut picked = BTreeSet::new();
    let mut state = seed;
    while picked.len() < most {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = (state ^ state >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        picked.insert(((mixed ^ mixed >> 31) % total as u64) as usize);
    }
    picked.into_iter().collect()
}

/// A value the original takes from its caller.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Read {
    Data { register: u8, size: u8 },
    Address { register: u8 },
    Memory { operand: EA, size: u8 },
}

impl Read {
    fn size(&self) -> u8 {
        match self {
            Read::Data { size, .. } | Read::Memory { size, .. } => *size,
            Read::Address { .. } => 4,
        }
    }

    /// The constraints that make it read `value`, or none when no state can.
    fn reading(&self, value: u32) -> Option<State> {
        let constraint = |place, at, value| Constraint { place, at, value };
        match *self {
            Read::Data { register, size } => {
                let place = match size {
                    1 => Place::DataByte,
                    2 => Place::DataWord,
                    _ => Place::DataLong,
                };
                Some(vec![constraint(
                    place,
                    u32::from(register),
                    value & mask(size),
                )])
            }
            Read::Address { register } => {
                let is_in_ram = (0xE0_1000..=0xFF_E000).contains(&(value & 0xFF_FFFF));
                (value & 1 == 0 && is_in_ram)
                    .then(|| vec![constraint(Place::AddressLong, u32::from(register), value)])
            }
            Read::Memory { operand, size } => {
                let value = value & mask(size);
                if matches!(operand.mode, Mode::Absw | Mode::Absl) {
                    let offset = operand.value & 0xFFFF;
                    return Some(vec![constraint(in_ram(size), offset, value)]);
                }
                let base = 0x1000 + u32::from(operand.reg) * 0x1000;
                let moved = if operand.mode == Mode::Predec {
                    -i32::from(size)
                } else {
                    operand.disp
                };
                let offset = base
                    .checked_add_signed(moved)
                    .filter(|offset| *offset <= 0xFFFF && (size == 1 || offset & 1 == 0))?;
                let mut state = vec![constraint(
                    Place::AddressInRam,
                    u32::from(operand.reg),
                    base,
                )];
                if operand.mode == Mode::Index {
                    if operand.xreg == operand.reg {
                        return None;
                    }
                    let place = if operand.xareg {
                        Place::AddressLong
                    } else {
                        Place::DataLong
                    };
                    state.push(constraint(place, u32::from(operand.xreg), 0));
                }
                state.push(constraint(in_ram(size), offset, value));
                Some(state)
            }
        }
    }
}

#[derive(Default)]
struct Reads {
    /// Where each register, 8 and up being the address registers, is first written.
    written: BTreeMap<u8, i64>,
    values: Vec<Read>,
    /// Reads that load an address register: they need a usable address there.
    pointers: Vec<Read>,
}

impl Reads {
    fn new(leaf: &Leaf) -> Reads {
        let mut reads = Reads::default();
        for insn in leaf.insns.values() {
            let written = insn.dst.and_then(|operand| match operand.mode {
                Mode::Dreg => Some(operand.reg),
                Mode::Areg => Some(8 + operand.reg),
                Mode::Ind
                | Mode::Postinc
                | Mode::Predec
                | Mode::Disp
                | Mode::Index
                | Mode::Absw
                | Mode::Absl
                | Mode::Pcdisp
                | Mode::Pcindex
                | Mode::Imm => None,
            });
            let loads = insn.op == Op::Movem && insn.extra.to_mem != Some(true);
            let loaded = insn.extra.regs.iter().flatten().filter(|_| loads);
            for register in written.into_iter().chain(loaded.copied()) {
                reads.written.entry(register).or_insert(insn.addr);
            }
        }
        for insn in leaf.insns.values() {
            reads.of_instruction(insn);
        }
        reads
    }

    fn is_input(&self, register: u8, address: i64) -> bool {
        self.written
            .get(&register)
            .is_none_or(|&written| written >= address)
    }

    fn register(&mut self, register: u8, size: u8, address: i64) {
        let known = self.values.iter().any(|read| match *read {
            Read::Data {
                register: known, ..
            } => known == register,
            Read::Address { register: known } => known + 8 == register,
            Read::Memory { .. } => false,
        });
        if register == 15 || known || !self.is_input(register, address) {
            return;
        }
        self.values.push(if register < 8 {
            Read::Data { register, size }
        } else {
            Read::Address {
                register: register - 8,
            }
        });
    }

    fn memory(&mut self, operand: EA, size: u8, address: i64, is_pointer: bool) {
        let is_known = match operand.mode {
            Mode::Ind | Mode::Postinc | Mode::Predec | Mode::Disp => {
                operand.reg == 7 || self.is_input(8 + operand.reg, address)
            }
            Mode::Index => {
                let index = operand.xreg + 8 * u8::from(operand.xareg);
                (operand.reg == 7 || self.is_input(8 + operand.reg, address))
                    && self.is_input(index, address)
            }
            Mode::Absw | Mode::Absl => operand.value & 0xFF_FFFF >= FIRST_RAM,
            Mode::Dreg | Mode::Areg | Mode::Pcdisp | Mode::Pcindex | Mode::Imm => false,
        };
        let mut operand = operand;
        if matches!(operand.mode, Mode::Absw | Mode::Absl) {
            operand = EA {
                value: operand.value & 0xFF_FFFF,
                ..EA::new(Mode::Absl)
            };
        }
        let read = Read::Memory { operand, size };
        let list = if is_pointer {
            &mut self.pointers
        } else {
            &mut self.values
        };
        if is_known && !list.contains(&read) {
            list.push(read);
        }
    }

    /// The registers `operand` is addressed through, and what it holds when `reads` says so.
    fn operand(&mut self, operand: EA, size: u8, address: i64, reads: bool, is_pointer: bool) {
        let through_register = matches!(
            operand.mode,
            Mode::Ind | Mode::Postinc | Mode::Predec | Mode::Disp | Mode::Index
        );
        if through_register {
            self.register(8 + operand.reg, 4, address);
        }
        if operand.mode == Mode::Index {
            let index = operand.xreg + 8 * u8::from(operand.xareg);
            self.register(index, if operand.xlong { 4 } else { 2 }, address);
        }
        if !reads {
            return;
        }
        if operand.mode == Mode::Dreg {
            self.register(operand.reg, size, address);
        } else if operand.mode == Mode::Areg {
            self.register(8 + operand.reg, 4, address);
        } else {
            self.memory(operand, size, address, is_pointer);
        }
    }

    fn of_instruction(&mut self, insn: &Insn) {
        let address = insn.addr;
        let size = operand_size(insn);
        if let Some(source) = insn.src {
            let reads = !matches!(insn.op, Op::Lea | Op::Pea);
            let is_pointer = insn.dst.is_some_and(|operand| operand.mode == Mode::Areg);
            self.operand(source, size, address, reads, is_pointer);
        }
        if let Some(target) = insn.dst {
            if insn.op == Op::Dbcc {
                self.register(target.reg, 2, address);
            } else {
                let only_writes = matches!(
                    insn.op,
                    Op::Move | Op::Movea | Op::Moveq | Op::Lea | Op::Pea | Op::Clr | Op::MoveFromSr
                );
                self.operand(target, size, address, !only_writes, false);
            }
        }
        if insn.op == Op::Movem && insn.extra.to_mem == Some(true) {
            for &register in insn.extra.regs.iter().flatten() {
                self.register(register, size, address);
            }
        }
    }
}

/// Everything `parts` fix, or none when two of them disagree.
fn merged<'a>(parts: impl IntoIterator<Item = &'a Constraint>) -> Option<State> {
    let mut state: State = Vec::new();
    let mut bytes = BTreeMap::new();
    for &part in parts {
        let size = match part.place {
            Place::RamByte => 1,
            Place::RamWord => 2,
            Place::RamLong => 4,
            Place::DataLong
            | Place::DataWord
            | Place::DataByte
            | Place::AddressLong
            | Place::AddressInRam
            | Place::AddressInRom
            | Place::Flags => {
                let is_address = |place| {
                    matches!(
                        place,
                        Place::AddressLong | Place::AddressInRam | Place::AddressInRom
                    )
                };
                let same = state.iter().find(|other| {
                    let is_ram = matches!(
                        other.place,
                        Place::RamByte | Place::RamWord | Place::RamLong
                    );
                    !is_ram
                        && other.at == part.at
                        && is_address(other.place) == is_address(part.place)
                });
                match same {
                    None => state.push(part),
                    Some(same) if *same == part => {}
                    Some(_) => return None,
                }
                continue;
            }
        };
        for (index, byte) in part.value.to_be_bytes()[4 - size..].iter().enumerate() {
            let offset = (part.at + index as u32) & 0xFFFF;
            if bytes.insert(offset, *byte).is_some_and(|old| old != *byte) {
                return None;
            }
        }
        state.push(part);
    }
    Some(state)
}

/// States in which two of the values read hold two literals of the rewrite, or differ by one.
pub fn paired(leaf: &Leaf, literals: &[u32], numbers: &[u32], seed: u64) -> Vec<State> {
    let reads = Reads::new(leaf);
    let usable = reads.pointers.iter().filter_map(|pointer| {
        pointer.reading(match pointer.size() {
            1 => 0x10,
            2 => 0xF000,
            _ => 0xFFFF_F000,
        })
    });
    let usable: State = usable.flatten().collect();
    let reads = reads.values;
    let both = |first: Option<State>, second: Option<State>| {
        merged(usable.iter().chain(&first?).chain(&second?))
    };
    let pairs = |ordered: bool| {
        let all = (0..reads.len()).flat_map(|a| (0..reads.len()).map(move |b| (a, b)));
        let pairs = all.filter(|(a, b)| a < b || (!ordered && a > b));
        pairs
            .map(|(a, b)| (&reads[a], &reads[b]))
            .collect::<Vec<_>>()
    };
    let mut states = Vec::new();
    let of_literals = pairs(true);
    let count = literals.len();
    for index in sample(of_literals.len() * count * count, MOST_STATES, seed) {
        let (first, second) = of_literals[index / count / count];
        states.extend(both(
            first.reading(literals[index / count % count]),
            second.reading(literals[index % count]),
        ));
    }
    let related = pairs(false);
    let total = related.len() * count * numbers.len() * 3;
    for index in sample(total, MOST_STATES, seed.wrapping_add(1)) {
        let rest = index / 3 / numbers.len();
        let (first, second) = related[rest / count];
        let literal = literals[rest % count];
        let value = numbers[index / 3 % numbers.len()] & mask(first.size());
        let other = match index % 3 {
            0 => value ^ literal,
            1 => value.wrapping_add(literal),
            _ => value.wrapping_sub(literal),
        };
        states.extend(both(first.reading(value), second.reading(other)));
    }
    states
}

/// Reads a fn_ADDR.states.txt: one state on each line, such as `a0=ram+0x400 ramw[0x41C]=7`.
pub fn written_by_hand(text: &str) -> Result<Vec<State>> {
    let form = Regex::new(
        r"^(?:(d)([0-7])(?:\.([lwb]))?|(a)([0-7])|(ccr)|(ram[wl]?)\[(\w+)\])=(ram\+|rom\+)?(\w+)$",
    )?;
    let mut states = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default();
        let mut state = Vec::new();
        for token in line.split_whitespace() {
            let found = form
                .captures(token)
                .with_context(|| format!("unknown constraint {token}"))?;
            state.push(constraint(&found).with_context(|| token.to_string())?);
        }
        if !state.is_empty() {
            states.push(state);
        }
    }
    Ok(states)
}

fn constraint(found: &regex::Captures) -> Result<Constraint> {
    let text = |index: usize| found.get(index).map(|group| group.as_str());
    let number = |index: usize| -> Result<u32> {
        let text = text(index).unwrap_or("0");
        Ok(match text.strip_prefix("0x") {
            Some(digits) => u32::from_str_radix(digits, 16)?,
            None => text.parse()?,
        })
    };
    let value = number(10)?;
    let (place, at, most) = match (text(1).or(text(4)).or(text(6)).or(text(7)), text(9)) {
        (Some("d"), None) => match text(3) {
            Some("b") => (Place::DataByte, number(2)?, 0xFF),
            Some("w") => (Place::DataWord, number(2)?, 0xFFFF),
            _ => (Place::DataLong, number(2)?, u32::MAX),
        },
        (Some("a"), None) => (Place::AddressLong, number(5)?, u32::MAX),
        (Some("a"), Some("ram+")) => (Place::AddressInRam, number(5)?, 0xFFFE),
        (Some("a"), Some(_)) => (Place::AddressInRom, number(5)?, 0x1F_FFFE),
        (Some("ccr"), None) => (Place::Flags, 0, 0x1F),
        (Some("ram"), None) => (Place::RamByte, number(8)?, 0xFF),
        (Some("ramw"), None) => (Place::RamWord, number(8)?, 0xFFFF),
        (Some("raml"), None) => (Place::RamLong, number(8)?, u32::MAX),
        _ => bail!("unknown constraint"),
    };
    ensure!(at <= 0xFFFF && value <= most, "out of range");
    let must_be_even = match place {
        Place::AddressInRam | Place::AddressInRom => value,
        Place::RamWord | Place::RamLong => at,
        Place::DataLong
        | Place::DataWord
        | Place::DataByte
        | Place::AddressLong
        | Place::Flags
        | Place::RamByte => 0,
    };
    ensure!(must_be_even & 1 == 0, "must be even");
    Ok(Constraint { place, at, value })
}
