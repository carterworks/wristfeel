//! What the harness knows about a function; `ristar-dev verify` writes it to a file for the harness to read.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Where an instruction gets or puts something: register bytes, flags, and which of its memory accesses.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Locations {
    /// Four bits for each of D0-D7, then of A0-A7: one for each byte.
    pub registers: u64,
    /// X, N, Z, V and C, from the lowest bit.
    pub flags: u8,
    /// 0 for none, [`ALL_ACCESSES`], or which one, from 1.
    pub memory: u8,
}

pub const ALL_ACCESSES: u8 = 0xFF;

impl std::ops::BitOr for Locations {
    type Output = Locations;

    fn bitor(self, other: Locations) -> Locations {
        Locations {
            registers: self.registers | other.registers,
            flags: self.flags | other.flags,
            memory: self.memory | other.memory,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Step {
    pub sets: Locations,
    pub uses: Locations,
}

/// What an instruction computes from what.
#[derive(Default, Serialize, Deserialize)]
pub struct Effects {
    pub steps: Vec<Step>,
    /// What decides where it goes on, or whether it traps.
    pub decides: Locations,
    pub address_registers: u64,
    pub reads: usize,
    pub writes: usize,
}

impl Effects {
    pub fn step(&mut self, sets: Locations, uses: Locations) {
        self.steps.push(Step { sets, uses });
    }
}

#[derive(Serialize, Deserialize)]
pub struct Insn {
    pub address: u32,
    pub effects: Effects,
    pub is_sync: bool,
    /// No run gets here.
    pub is_dead: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Edge {
    pub from: u32,
    pub to: u32,
    pub is_dead: bool,
}

/// How often a loop repeats.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Count {
    #[default]
    Zero,
    One,
    Many,
}

#[derive(Serialize, Deserialize)]
pub struct Loop {
    pub head: u32,
    pub back: u32,
    pub impossible: BTreeSet<Count>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ExitKind {
    Return,
    Jump,
    /// Runs on into the next function.
    Fall,
    Computed,
    DivideByZero,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Exit {
    pub site: u32,
    pub target: u32,
    pub kind: ExitKind,
}

#[derive(Serialize, Deserialize)]
pub struct Divide {
    pub site: u32,
    /// The data register that holds the divisor, when one does.
    pub register: Option<u8>,
    pub never_by_zero: bool,
}

/// A data register that callers load with how often a loop runs.
#[derive(Serialize, Deserialize)]
pub struct Counter {
    pub register: u8,
    pub loops: Vec<usize>,
    /// How many different values callers load.
    pub values: usize,
    pub highest: u16,
}

/// What a directed state fixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Place {
    Data,
    DataWord,
    DataByte,
    Address,
    AddressInRam,
    AddressInRom,
    Flags,
    RamByte,
    RamWord,
    RamLong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Constraint {
    pub place: Place,
    /// A register's number, or an offset in RAM.
    pub at: u32,
    pub value: u32,
}

pub type State = Vec<Constraint>;

/// The lines of the function's states.txt.
#[derive(Default, Serialize, Deserialize)]
pub struct ByHand {
    pub states: Vec<State>,
    /// How often the harness goes through the lines.
    pub repeats: usize,
}

#[derive(Serialize, Deserialize)]
pub struct Case {
    /// In the order of their addresses.
    pub insns: Vec<Insn>,
    pub edges: Vec<Edge>,
    pub loops: Vec<Loop>,
    pub exits: Vec<Exit>,
    /// Where each jump through a table leads: site and target.
    pub jump_targets: Vec<(u32, u32)>,
    /// The tables that jumps index with an address register.
    pub passed_tables: Vec<u32>,
    pub divides: Vec<Divide>,
    pub counters: Vec<Counter>,
    /// The numbers worth trying as input.
    pub pool: Vec<u32>,
    pub by_hand: ByHand,
    /// One state for each value that a caller loads into a counter.
    pub counted: Vec<State>,
    /// States that put two related values together.
    pub paired: Vec<State>,
    /// How many states to try for each directed one.
    pub variants: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Source {
    ByHand,
    Counted,
    Paired,
}

impl ByHand {
    /// Which of the lines a directed state is from.
    pub fn line(&self, directed: usize) -> usize {
        directed % self.states.len()
    }
}

impl Case {
    /// Where the instruction at `address` is in the list; past its end when there is none.
    pub fn place(&self, address: u32) -> usize {
        let place = self
            .insns
            .binary_search_by_key(&address, |insn| insn.address);
        place.unwrap_or(self.insns.len())
    }

    /// The directed states in the order they are tried.
    pub fn directed(&self, line: usize) -> Option<(Source, &State)> {
        let by_hand = &self.by_hand.states;
        let after = by_hand.len() * self.by_hand.repeats;
        if line < after {
            return Some((Source::ByHand, &by_hand[self.by_hand.line(line)]));
        }
        let line = line - after;
        match self.counted.get(line) {
            Some(state) => Some((Source::Counted, state)),
            None => {
                let paired = self.paired.get(line - self.counted.len());
                paired.map(|state| (Source::Paired, state))
            }
        }
    }
}
