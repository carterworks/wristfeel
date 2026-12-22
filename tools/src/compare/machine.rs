//! What the original and the rewrite run on: ROM, RAM, and a record of what they do.

use std::rc::Rc;

use super::case::{Case, Exit, ExitKind};
use super::cpu::Cpu;
use super::ram::{self, Ram};
use super::random::Random;
use super::trace::Trace;

pub const MOST_INSNS: usize = 4_000_000;
/// The basic blocks a sanitized rewrite may run.
const MOST_BLOCKS: usize = 4_000_000;
pub const MOST_SYNCS: usize = 1 << 20;
const MOST_READS: usize = 4096;
const MOST_ACCESSES: usize = 256;
/// Perturbing rewrites each address read at each sync point. Beyond this many writes, a run goes on unperturbed.
const MOST_PERTURBING: usize = 1 << 24;
/// What an interrupt may write below the stack pointer.
const INTERRUPT_FRAME: u32 = 32;

const ROM_END: u32 = 0x40_0000;
const RAM_START: u32 = 0xE0_0000;

/// Where `address` is in RAM.
pub fn ram_offset(address: u32) -> Option<u32> {
    let address = address & 0xFF_FFFF;
    (address >= RAM_START).then_some(address & 0xFFFF)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Original,
    Rewrite,
}

#[derive(Clone, Copy, PartialEq)]
pub enum FaultKind {
    Odd,
    WritesRom,
    Outside,
}

#[derive(Clone, Copy)]
pub struct Fault {
    pub kind: FaultKind,
    pub address: u32,
}

/// Why the running function was stopped.
#[derive(Clone, Copy, PartialEq)]
pub enum Stop {
    Fault,
    Trap(u32),
    TooManyInsns,
    TooManySyncs,
    TooManyBlocks,
    /// The original came back to a loop with nothing changed.
    Endless,
    /// It went where the original does not.
    Left,
    Exit,
    /// It reached the sync point whose RAM is wanted.
    Reached,
}

pub struct Record {
    pub pc: u32,
    pub cpu: Cpu,
    pub ram_sums: [u64; 2],
}

/// What one side did.
pub struct Run {
    pub syncs: Vec<Record>,
    /// By the places of instructions, edges and loops in the case.
    pub reached: Vec<bool>,
    pub taken: Vec<bool>,
    pub repeats: Vec<u32>,
    pub insns: usize,
    perturbed: usize,
    pub is_perturbed_in_part: bool,
    pub fault: Option<Fault>,
    pub exit: Exit,
    /// RAM the rewrite read and the original did not.
    pub extra_read: Option<u32>,
    pub cpu: Cpu,
    pub ram: Ram,
}

impl Run {
    fn new(case: &Case, ram: &Ram) -> Run {
        Run {
            syncs: Vec::new(),
            reached: vec![false; case.insns.len()],
            taken: vec![false; case.edges.len()],
            repeats: vec![0; case.loops.len()],
            insns: 0,
            perturbed: 0,
            is_perturbed_in_part: false,
            fault: None,
            exit: RETURN,
            extra_read: None,
            cpu: Cpu::default(),
            ram: ram.clone(),
        }
    }

    fn reset(&mut self) {
        self.syncs.clear();
        self.reached.fill(false);
        self.taken.fill(false);
        self.repeats.fill(0);
        self.insns = 0;
        self.perturbed = 0;
        self.is_perturbed_in_part = false;
        self.fault = None;
        self.exit = RETURN;
        self.extra_read = None;
    }
}

const RETURN: Exit = Exit {
    site: 0,
    target: 0,
    kind: ExitKind::Return,
};

#[derive(Clone, Copy)]
pub struct Read {
    pub offset: u32,
    pub size: u8,
    pub value: u32,
}

#[derive(Clone, Copy)]
pub struct Access {
    pub address: u32,
    pub size: u8,
    pub is_write: bool,
}

/// What the original read from RAM, each address once, and where it touched RAM.
#[derive(Clone, Default)]
pub struct Reads {
    pub list: Vec<Read>,
    pub is_cut_short: bool,
    pub accesses: Vec<Access>,
    /// The first divisor each divide took from a register.
    pub divisors: Vec<Option<u16>>,
}

/// Brent's way to find a cycle: compare with a snapshot taken after 1, 2, 4, 8... steps.
struct Cycle {
    steps: u64,
    next_snapshot: u64,
    head: u32,
    cpu: Cpu,
    ram: Ram,
}

/// What was done to RAM while preparing a state.
pub mod mark {
    pub const MUTATED: u8 = 1;
    pub const REPAIRED: u8 = 2;
    /// Its value is what the state is for.
    pub const FIXED: u8 = 4;
}

/// Numbers for bytes of RAM, forgotten all at once.
pub struct Stamps {
    stamps: Vec<u32>,
    current: u32,
}

impl Stamps {
    pub fn new() -> Stamps {
        Stamps {
            stamps: vec![0; ram::SIZE],
            current: 1,
        }
    }

    pub fn clear(&mut self) {
        self.current += 1;
    }

    pub fn has(&self, offset: u32) -> bool {
        self.stamps[offset as usize % ram::SIZE] == self.current
    }

    /// Returns whether it is new.
    pub fn insert(&mut self, offset: u32) -> bool {
        let stamp = &mut self.stamps[offset as usize % ram::SIZE];
        let is_new = *stamp != self.current;
        *stamp = self.current;
        is_new
    }
}

/// How the values that were read change at each sync point, as an interrupt might change them.
struct Perturbing {
    state: u64,
    reads: Vec<Read>,
}

pub struct Machine {
    pub case: Rc<Case>,
    rom: Vec<u8>,
    pub seed: u64,
    pub ram: Ram,
    pub side: Side,
    pub original: Run,
    pub rewrite: Run,
    /// The original's current instruction.
    at: Option<usize>,
    cycle: Cycle,
    blocks: usize,
    pub reads: Reads,
    is_logging: bool,
    logged: Stamps,
    /// What the original read in the run that the rewrite is compared with.
    read_by_original: Stamps,
    pub marks: Vec<u8>,
    perturbing: Option<Perturbing>,
    /// The sync point to stop at.
    wanted: Option<usize>,
    pub trace: Trace,
}

type Step<T> = Result<T, Stop>;

impl Machine {
    pub fn new(case: Rc<Case>, rom: Vec<u8>, seed: u64) -> Machine {
        let ram = Ram::new(seed);
        Machine {
            rom,
            seed,
            side: Side::Original,
            original: Run::new(&case, &ram),
            rewrite: Run::new(&case, &ram),
            at: None,
            cycle: Cycle {
                steps: 0,
                next_snapshot: 1,
                head: 0,
                cpu: Cpu::default(),
                ram: ram.clone(),
            },
            blocks: 0,
            reads: Reads::default(),
            is_logging: false,
            logged: Stamps::new(),
            read_by_original: Stamps::new(),
            marks: vec![0; ram::SIZE],
            perturbing: None,
            wanted: None,
            trace: Trace::new(),
            case,
            ram,
        }
    }

    /// Gets ready to run one side from `ram`.
    pub fn start(&mut self, side: Side, ram: &Ram) {
        self.side = side;
        self.run().reset();
        self.at = None;
        self.cycle.steps = 0;
        self.cycle.next_snapshot = 1;
        self.blocks = 0;
        self.ram.copy_from(ram);
    }

    pub fn log_reads(&mut self, is_logging: bool) {
        self.is_logging = is_logging;
        if is_logging {
            self.reads.list.clear();
            self.reads.is_cut_short = false;
            self.reads.accesses.clear();
            self.reads.divisors = vec![None; self.case.divides.len()];
            self.logged.clear();
        }
    }

    /// Changes `reads` at every sync point of the runs to come, by random numbers that `state` picks.
    pub fn perturb(&mut self, with: Option<(u64, Vec<Read>)>) {
        self.perturbing = with.map(|(state, reads)| Perturbing { state, reads });
    }

    pub fn stop_at_sync(&mut self, wanted: Option<usize>) {
        self.wanted = wanted;
    }

    pub fn expect_reads_of_original(&mut self) {
        self.read_by_original.clear();
    }

    fn run(&mut self) -> &mut Run {
        match self.side {
            Side::Original => &mut self.original,
            Side::Rewrite => &mut self.rewrite,
        }
    }

    fn fault<T>(&mut self, kind: FaultKind, address: u32) -> Step<T> {
        self.run().fault = Some(Fault { kind, address });
        Err(Stop::Fault)
    }

    fn peek(&mut self, address: u32, size: u8) -> Step<u32> {
        if size > 1 && address & 1 != 0 {
            return self.fault(FaultKind::Odd, address);
        }
        if size == 4 {
            let high = self.peek(address, 2)?;
            return Ok(high << 16 | self.peek(address.wrapping_add(2), 2)?);
        }
        if let Some(offset) = ram_offset(address) {
            return Ok(self.ram.get(offset, size));
        }
        let start = address & 0xFF_FFFF;
        if start >= ROM_END {
            return self.fault(FaultKind::Outside, address);
        }
        let bytes = (start..start + u32::from(size))
            .map(|at| self.rom.get(at as usize).copied().unwrap_or(0xFF));
        Ok(bytes.fold(0, |value, byte| value << 8 | u32::from(byte)))
    }

    pub fn read(&mut self, address: u32, size: u8) -> Step<u32> {
        let value = self.peek(address, size)?;
        match self.side {
            Side::Original => {
                self.trace.read(address, size, self.at);
                self.log_read(address, size, value);
            }
            Side::Rewrite => self.check_read(address, size),
        }
        Ok(value)
    }

    fn log_read(&mut self, address: u32, size: u8, value: u32) {
        let Some(offset) = ram_offset(address) else {
            return;
        };
        for index in 0..u32::from(size) {
            self.read_by_original.insert(offset + index);
        }
        if self.is_logging && self.logged.insert(offset) {
            if self.reads.list.len() < MOST_READS {
                self.reads.list.push(Read {
                    offset,
                    size,
                    value,
                });
            } else {
                self.reads.is_cut_short = true;
            }
        }
        self.log_access(address, size, false);
    }

    /// A rewrite that reads more could depend on a byte that is random here but always the same in the game.
    fn check_read(&mut self, address: u32, size: u8) {
        let Some(offset) = ram_offset(address) else {
            return;
        };
        let mut bytes = 0..u32::from(size);
        let extra = bytes.find(|index| !self.read_by_original.has(offset + index));
        if let Some(index) = extra.filter(|_| self.rewrite.extra_read.is_none()) {
            self.rewrite.extra_read = Some(address.wrapping_add(index));
        }
    }

    fn log_access(&mut self, address: u32, size: u8, is_write: bool) {
        let is_wanted = self.is_logging && self.side == Side::Original;
        if is_wanted && ram_offset(address).is_some() && self.reads.accesses.len() < MOST_ACCESSES {
            self.reads.accesses.push(Access {
                address: address & 0xFF_FFFF,
                size,
                is_write,
            });
        }
    }

    pub fn write(&mut self, address: u32, size: u8, value: u32) -> Step<()> {
        self.log_access(address, size, true);
        if size > 1 && address & 1 != 0 {
            return self.fault(FaultKind::Odd, address);
        }
        let Some(offset) = ram_offset(address) else {
            let is_rom = address & 0xFF_FFFF < ROM_END;
            let kind = if is_rom {
                FaultKind::WritesRom
            } else {
                FaultKind::Outside
            };
            return self.fault(kind, address);
        };
        if self.side == Side::Original {
            self.trace.write(address, size, self.at);
        }
        if size == 4 && address & 0xFF_FFFF == 0xFF_FFFE {
            // The second half would go to ROM address 0.
            self.ram.put(offset, value >> 16, 2);
            return self.fault(FaultKind::WritesRom, address.wrapping_add(2));
        }
        self.ram.put(offset, value, size);
        Ok(())
    }

    /// Runs before each instruction of the original.
    pub fn insn(&mut self, cpu: &Cpu, pc: u32) -> Step<()> {
        self.original.insns += 1;
        if self.original.insns > MOST_INSNS {
            return Err(Stop::TooManyInsns);
        }
        let case = Rc::clone(&self.case);
        let place = case.insns.binary_search_by_key(&pc, |insn| insn.address);
        let place = place.map_err(|_| Stop::Left)?;
        if let Some(from) = self.at {
            self.follow(cpu, case.insns[from].address, pc)?;
        }
        self.trace.step(place, &self.original.taken);
        self.at = Some(place);
        self.original.reached[place] = true;
        if self.is_logging {
            for (divide, found) in case.divides.iter().zip(&mut self.reads.divisors) {
                if let Some(register) = divide.register.filter(|_| divide.site == pc) {
                    found.get_or_insert(cpu.d[usize::from(register)] as u16);
                }
            }
        }
        if case.insns[place].is_sync {
            self.sync(cpu, pc)?;
        }
        Ok(())
    }

    fn follow(&mut self, cpu: &Cpu, from: u32, to: u32) -> Step<()> {
        let case = Rc::clone(&self.case);
        let edge = case
            .edges
            .binary_search_by_key(&(from, to), |edge| (edge.from, edge.to));
        self.original.taken[edge.map_err(|_| Stop::Left)?] = true;
        let repeated = case
            .loops
            .iter()
            .position(|each| each.back == from && each.head == to);
        if let Some(repeated) = repeated {
            self.original.repeats[repeated] += 1;
            // While perturbed, the values it reads change, so nothing repeats for ever.
            if self.perturbing.is_none() {
                self.check_cycle(cpu, to)?;
            }
        }
        Ok(())
    }

    fn check_cycle(&mut self, cpu: &Cpu, head: u32) -> Step<()> {
        let cpu = cpu.timeless();
        let cycle = &mut self.cycle;
        if cycle.steps > 0
            && head == cycle.head
            && cpu == cycle.cpu
            && self.ram.sums == cycle.ram.sums
            && self.ram.bytes() == cycle.ram.bytes()
        {
            return Err(Stop::Endless);
        }
        cycle.steps += 1;
        if cycle.steps == cycle.next_snapshot {
            cycle.next_snapshot *= 2;
            cycle.head = head;
            cycle.cpu = cpu;
            cycle.ram.copy_from(&self.ram);
        }
        Ok(())
    }

    /// How often the original had gone back in a loop when it was found to be endless.
    pub fn cycle(&self) -> (u32, u64) {
        (self.cycle.head, self.cycle.steps)
    }

    pub fn sync(&mut self, cpu: &Cpu, pc: u32) -> Step<()> {
        let (cpu, ram_sums, wanted) = (cpu.settled(), self.ram.sums, self.wanted);
        let run = self.run();
        if run.syncs.len() == MOST_SYNCS {
            return Err(Stop::TooManySyncs);
        }
        if wanted == Some(run.syncs.len()) {
            return Err(Stop::Reached);
        }
        run.syncs.push(Record { pc, cpu, ram_sums });
        if run.syncs.len() > 1 {
            self.change_reads(cpu.a[7]);
        }
        Ok(())
    }

    fn change_reads(&mut self, stack_pointer: u32) {
        let Some(perturbing) = self.perturbing.take() else {
            return;
        };
        let run = self.run();
        let work = perturbing.reads.len() + INTERRUPT_FRAME as usize;
        run.is_perturbed_in_part |= run.perturbed + work > MOST_PERTURBING;
        let index = run.syncs.len() as u64;
        if !run.is_perturbed_in_part {
            run.perturbed += work;
            let which = index.wrapping_mul(0x632B_E59B_D9B4_E019);
            let mut random = Random::new(self.seed, perturbing.state, which);
            for read in &perturbing.reads {
                self.change_read(read, &mut random);
            }
            for below in 1..=INTERRUPT_FRAME {
                let byte = random.next() as u8;
                self.ram.put_byte(stack_pointer.wrapping_sub(below), byte);
            }
        }
        self.perturbing = Some(perturbing);
    }

    fn change_read(&mut self, read: &Read, random: &mut Random) {
        let choice = random.next();
        if choice & 1 != 0 {
            return;
        }
        let value = if self.is_marked(read.offset, mark::REPAIRED) {
            // Still a pointer to nearby.
            let near = (choice >> 8) as u32 & 0x7F;
            self.ram.get(read.offset, read.size) ^ near << 1
        } else if choice & 2 != 0 {
            random.one_of(&self.case.pool)
        } else {
            random.word()
        };
        self.ram.put(read.offset, value, read.size);
    }

    pub fn is_marked(&self, offset: u32, mark: u8) -> bool {
        self.marks[offset as usize % ram::SIZE] & mark != 0
    }

    pub fn mark(&mut self, offset: u32, mark: u8) {
        self.marks[offset as usize % ram::SIZE] |= mark;
    }

    /// The original goes on in another function.
    pub fn leave_original(&mut self, cpu: &Cpu, target: u32) -> Stop {
        let site = cpu.insn_pc & 0xFF_FFFF;
        match self.direct_exit(site, target) {
            Some(kind) => self.exit(kind, site, target),
            None => Stop::Left,
        }
    }

    pub fn jump(&mut self, cpu: &Cpu) -> Stop {
        let (site, target) = (cpu.jump_from & 0xFF_FFFF, cpu.pc & 0xFF_FFFF);
        let mut exits = self.case.exits.iter();
        let kind = if exits.any(|exit| exit.kind == ExitKind::Computed && exit.site == site) {
            Some(ExitKind::Computed)
        } else {
            self.direct_exit(site, target)
                .filter(|_| self.side == Side::Rewrite)
        };
        match kind {
            Some(kind) => self.exit(kind, site, target),
            None => Stop::Left,
        }
    }

    /// How the original goes to `target`: from `site` if it does, or else from anywhere.
    fn direct_exit(&self, site: u32, target: u32) -> Option<ExitKind> {
        let direct = self.case.exits.iter().filter(|exit| {
            matches!(exit.kind, ExitKind::Jump | ExitKind::Fall) && exit.target == target
        });
        let here = direct.clone().find(|exit| exit.site == site);
        here.or(direct.clone().next()).map(|exit| exit.kind)
    }

    fn exit(&mut self, kind: ExitKind, site: u32, target: u32) -> Stop {
        self.run().exit = Exit { site, target, kind };
        Stop::Exit
    }

    /// The game ends at a divide by zero, so that is one way out; any other trap is not.
    pub fn trap(&mut self, pc: u32, is_divide: bool) -> Stop {
        let site = pc & 0xFF_FFFF;
        if is_divide && self.case.divides.iter().any(|divide| divide.site == site) {
            self.exit(ExitKind::DivideByZero, site, site)
        } else {
            Stop::Trap(pc)
        }
    }

    pub fn block(&mut self) -> Step<()> {
        if self.side == Side::Rewrite {
            self.blocks += 1;
            if self.blocks > MOST_BLOCKS {
                return Err(Stop::TooManyBlocks);
            }
        }
        Ok(())
    }

    pub fn rom_size(&self) -> usize {
        self.rom.len()
    }
}
