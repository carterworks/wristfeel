//! Records a run of the original, and finds which of its inputs led it along an edge.

use std::collections::HashSet;
use std::ops::Range;

use super::case::{ALL_ACCESSES, Case};
use super::cpu::Cpu;
use super::machine::{Stamps, ram_offset};
use super::ram::Ram;

const MOST_STEPS: usize = 1 << 21;
const MOST_EVENTS: usize = 1 << 20;

#[derive(Clone, Copy)]
pub struct Event {
    step: usize,
    pub address: u32,
    /// The instruction's place in the case.
    pub place: Option<usize>,
    size: u8,
    /// A bit for each byte that nothing had written before.
    pub from_start: u8,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Off,
    /// Until the run takes this edge.
    Until(usize),
    /// Only this many reads.
    Reads(usize),
}

pub struct Trace {
    mode: Mode,
    /// The places of the instructions that ran.
    steps: Vec<usize>,
    pub reads: Vec<Event>,
    writes: Vec<Event>,
    written: Stamps,
    is_cut_short: bool,
    /// How many steps led to the edge.
    edge_step: Option<usize>,
}

/// A byte that a run read from RAM: which of its reads, and which byte of that.
pub struct Pin {
    pub event: usize,
    pub place: Option<usize>,
    pub byte: u8,
    pub value: u8,
}

/// The inputs that led a run along an edge.
pub struct Pins {
    pub cpu: Cpu,
    /// As in [`super::case::Locations`].
    pub registers: u64,
    pub flags: u8,
    pub bytes: Vec<Pin>,
}

impl Trace {
    pub fn new() -> Trace {
        Trace {
            mode: Mode::Off,
            steps: Vec::new(),
            reads: Vec::new(),
            writes: Vec::new(),
            written: Stamps::new(),
            is_cut_short: false,
            edge_step: None,
        }
    }

    fn start(&mut self, mode: Mode) {
        self.mode = mode;
        self.steps.clear();
        self.reads.clear();
        self.writes.clear();
        self.written.clear();
        self.is_cut_short = false;
        self.edge_step = None;
    }

    pub fn start_until(&mut self, edge: usize) {
        self.start(Mode::Until(edge));
    }

    pub fn start_reads(&mut self, most: usize) {
        self.start(Mode::Reads(most));
    }

    pub fn stop(&mut self) {
        self.mode = Mode::Off;
    }

    /// Whether the run took the edge, and all that led to it was recorded.
    pub fn is_complete(&self) -> bool {
        !self.is_cut_short && self.edge_step.is_some()
    }

    pub fn step(&mut self, place: usize, taken: &[bool]) {
        let Mode::Until(edge) = self.mode else {
            return;
        };
        if taken[edge] {
            // What comes after decides nothing about the edge.
            self.edge_step = self.steps.len().checked_sub(1);
            self.mode = Mode::Off;
        } else if self.steps.len() < MOST_STEPS {
            self.steps.push(place);
        } else {
            self.is_cut_short = true;
            self.mode = Mode::Off;
        }
    }

    pub fn read(&mut self, address: u32, size: u8, place: Option<usize>) {
        let most = match self.mode {
            Mode::Off => return,
            Mode::Until(_) => MOST_EVENTS,
            Mode::Reads(most) => most.min(MOST_EVENTS),
        };
        if self.reads.len() >= most {
            self.is_cut_short |= most == MOST_EVENTS;
            return;
        }
        let from_start = ram_offset(address).map_or(0, |offset| {
            let bytes = (0..size).filter(|byte| !self.written.has(offset + u32::from(*byte)));
            bytes.map(|byte| 1 << byte).sum()
        });
        self.reads.push(Event {
            step: self.steps.len().saturating_sub(1),
            address: address & 0xFF_FFFF,
            place,
            size,
            from_start,
        });
    }

    pub fn write(&mut self, address: u32, size: u8, place: Option<usize>) {
        if self.mode == Mode::Off {
            return;
        }
        for byte in 0..u32::from(size) {
            self.written.insert(address.wrapping_add(byte));
        }
        if !matches!(self.mode, Mode::Until(_)) {
            return;
        }
        if self.writes.len() >= MOST_EVENTS {
            self.is_cut_short = true;
            return;
        }
        self.writes.push(Event {
            step: self.steps.len().saturating_sub(1),
            address: address & 0xFF_FFFF,
            place,
            size,
            from_start: 0,
        });
    }

    /// Goes back from the edge and keeps the inputs of every decision on the way: what each needs, what that was
    /// computed from, and so on to the start. A byte of ROM is given by its address, so that is needed instead.
    pub fn pins(&self, case: &Case, cpu: Cpu, ram: &Ram) -> Pins {
        let mut slice = Slice {
            trace: self,
            ram,
            registers: 0,
            flags: 0,
            needed: HashSet::new(),
            pinned: HashSet::new(),
            pins: Vec::new(),
        };
        let last = self.edge_step.map_or(0, |step| step + 1);
        for step in (0..last).rev() {
            slice.step_back(case, step);
        }
        slice.pins.reverse();
        Pins {
            cpu,
            registers: slice.registers,
            flags: slice.flags,
            bytes: slice.pins,
        }
    }
}

/// The events of one step.
fn events_of(events: &[Event], step: usize) -> Range<usize> {
    let start = events.partition_point(|event| event.step < step);
    start..events.partition_point(|event| event.step <= step)
}

/// The events that `which` of an instruction's `expected` accesses stands for.
fn selected(which: u8, expected: usize, events: &Range<usize>) -> Range<usize> {
    let nth = usize::from(which);
    if which == 0 {
        0..0
    } else if which != ALL_ACCESSES && expected == events.len() && nth <= events.len() {
        events.start + nth - 1..events.start + nth
    } else {
        events.clone()
    }
}

struct Slice<'a> {
    trace: &'a Trace,
    ram: &'a Ram,
    registers: u64,
    flags: u8,
    /// Offsets in RAM.
    needed: HashSet<u32>,
    pinned: HashSet<(usize, u8)>,
    pins: Vec<Pin>,
}

fn offsets(event: &Event) -> impl Iterator<Item = u32> {
    let start = event.address;
    (0..u32::from(event.size)).map(move |byte| (start + byte) & 0xFFFF)
}

impl Slice<'_> {
    fn step_back(&mut self, case: &Case, step: usize) {
        let effects = &case.insns[self.trace.steps[step]].effects;
        let reads = events_of(&self.trace.reads, step);
        let writes = events_of(&self.trace.writes, step);
        let writes_of = |which| {
            let written = selected(which, effects.writes, &writes);
            self.trace.writes[written].iter().flat_map(offsets)
        };
        let is_needed = |step: &&super::case::Step| {
            step.sets.registers & self.registers != 0
                || step.sets.flags & self.flags != 0
                || writes_of(step.sets.memory).any(|offset| self.needed.contains(&offset))
        };
        let active: Vec<_> = effects.steps.iter().filter(is_needed).collect();
        for step in &active {
            self.registers &= !step.sets.registers;
            self.flags &= !step.sets.flags;
            for offset in writes_of(step.sets.memory) {
                self.needed.remove(&offset);
            }
        }
        for step in &active {
            self.registers |= step.uses.registers;
            self.flags |= step.uses.flags;
            for event in selected(step.uses.memory, effects.reads, &reads) {
                if ram_offset(self.trace.reads[event].address).is_some() {
                    self.need_read(event);
                } else {
                    self.registers |= effects.address_registers;
                }
            }
        }
        self.registers |= effects.decides.registers;
        self.flags |= effects.decides.flags;
    }

    fn need_read(&mut self, event: usize) {
        let read = &self.trace.reads[event];
        for (byte, offset) in (0..).zip(offsets(read)) {
            if read.from_start & 1 << byte == 0 {
                self.needed.insert(offset);
            } else if self.pinned.insert((event, byte)) {
                self.pins.push(Pin {
                    event,
                    place: read.place,
                    byte,
                    value: self.ram.byte(offset),
                });
            }
        }
    }
}
