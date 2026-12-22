//! Which starting states there are, and how each is drawn.

use super::case::{Case, Constraint, Place, Source, State};
use super::cpu::{self, Cpu};
use super::machine::{Machine, mark};
use super::ram::Ram;
use super::random::{Random, mix};
use super::trace::Pins;

/// Callers can make a loop run 65,536 times. States that no caller or person chose stay at or below this.
pub const COUNTER_CAP: u16 = 0xFF;

/// Names a state: everything about it follows from this and the seed.
#[derive(Clone, Copy)]
pub enum Token {
    Generated(u64),
    Directed {
        line: usize,
        attempt: u64,
        is_perturbed: bool,
    },
    /// A state with the inputs that led `parent` along an edge, and all else random.
    Focused {
        parent: Parent,
        attempt: u64,
    },
}

#[derive(Clone, Copy)]
pub enum Parent {
    Generated(u64),
    /// A directed state written by hand. `slot` tells it apart from the other edges' parents.
    ByHand {
        slot: usize,
        line: usize,
        attempt: u64,
    },
}

impl Parent {
    pub fn token(self) -> Token {
        match self {
            Parent::Generated(number) => Token::Generated(number),
            Parent::ByHand { line, attempt, .. } => Token::directed(line, attempt),
        }
    }
}

const DIRECTED: u64 = 0xD << 60;
const FOCUSED: u64 = 0xE << 60;
const FOCUSED_BY_HAND: u64 = 0xF << 60;

impl Token {
    pub fn directed(line: usize, attempt: u64) -> Token {
        Token::Directed {
            line,
            attempt,
            is_perturbed: attempt & 1 != 0,
        }
    }

    pub fn number(self) -> u64 {
        match self {
            Token::Generated(number) => number,
            Token::Directed { line, attempt, .. } => DIRECTED | (line as u64) << 32 | attempt,
            Token::Focused { parent, attempt } => {
                let parent = match parent {
                    Parent::Generated(number) => FOCUSED | number << 24,
                    Parent::ByHand { slot, .. } => FOCUSED_BY_HAND | (slot as u64) << 24,
                };
                parent | attempt & 0xFF_FFFF
            }
        }
    }

    /// Whether the numbers the function compares with are put where it reads.
    pub fn is_boundary(self) -> bool {
        match self {
            Token::Generated(number)
            | Token::Focused {
                parent: Parent::Generated(number),
                ..
            } => number & 1 != 0,
            Token::Directed { .. } | Token::Focused { .. } => false,
        }
    }

    /// Whether RAM changes at sync points.
    pub fn is_perturbed(self) -> bool {
        match self {
            Token::Generated(number) => number >> 1 & 1 != 0,
            Token::Directed { is_perturbed, .. } => is_perturbed,
            Token::Focused { attempt, .. } => attempt & 1 != 0,
        }
    }

    pub fn is_generated(self) -> bool {
        matches!(self, Token::Generated(_))
    }

    /// Where a directed state is from, and what it fixes.
    pub fn directed_state(self, case: &Case) -> Option<(Source, &State)> {
        match self {
            Token::Directed { line, .. } => case.directed(line),
            Token::Generated(_) | Token::Focused { .. } => None,
        }
    }

    pub fn source(self, case: &Case) -> Option<Source> {
        self.directed_state(case).map(|(source, _)| source)
    }
}

/// What a state of the machine starts from.
pub struct Start {
    pub cpu: Cpu,
    pub ram: Ram,
}

/// The game writes RAM addresses in these three ways, so a rewrite must not tell them apart.
const RAM_BASES: [u32; 3] = [0x00FF_0000, 0xFFFF_0000, 0x00E0_0000];

fn ram_address(random: &mut Random, offset: u32) -> u32 {
    random.pick(&RAM_BASES) | offset
}

fn likely_address(random: &mut Random, passed_tables: &[u32], rom_size: usize) -> u32 {
    match random.below(100) {
        0..85 => {
            let offset = random.word() & 0xFFFE;
            ram_address(random, offset)
        }
        85..95 if !passed_tables.is_empty() => random.pick(passed_tables),
        85..95 => random.below((rom_size / 2).max(1)) as u32 * 2,
        _ => random.word() & 0xFF_FFFE,
    }
}

impl Start {
    /// Draws everything.
    fn randomise(&mut self, random: &mut Random, machine: &Machine) {
        let mut cpu = Cpu::from_bytes(&std::array::from_fn::<_, { cpu::SIZE }, _>(|_| {
            random.next() as u8
        }));
        for address in &mut cpu.a[..7] {
            *address = likely_address(random, &machine.case.passed_tables, machine.rom_size());
        }
        let stack = 0x800 + (random.word() & 0xF7FE);
        cpu.a[7] = ram_address(random, stack);
        for flag in [
            &mut cpu.x, &mut cpu.n, &mut cpu.z, &mut cpu.v, &mut cpu.c, &mut cpu.s,
        ] {
            *flag &= 1;
        }
        cpu.imask &= 7;
        cpu.irq &= 7;
        cpu.cycles = (random.next() & 0xFF_FFFF_FFFF) as i64;
        cpu.pending = random.below(2048) as i64;
        // In the past, so that every SYNC calls m68k_sync.
        cpu.cycle_end = cpu.cycles - (random.next() & 0xFFFF) as i64;
        // Close enough for either outcome of a test for the next refresh.
        cpu.refresh_deadline = cpu.cycles + (cpu.cycles >> 8 & 0xFFF);
        self.cpu = cpu;
        self.ram.randomise(random);
    }

    pub fn draw(&mut self, token: Token, machine: &mut Machine) {
        let mut random = Random::new(machine.seed, token.number(), 0x51ED_2701);
        self.randomise(&mut random, machine);
        machine.marks.fill(0);
        let case = std::rc::Rc::clone(&machine.case);
        for constraint in token
            .directed_state(&case)
            .into_iter()
            .flat_map(|(_, state)| state)
        {
            self.apply(constraint, token, machine);
        }
    }

    fn apply(&mut self, constraint: &Constraint, token: Token, machine: &mut Machine) {
        let Constraint { place, at, value } = *constraint;
        let size = match place {
            Place::RamByte => 1,
            Place::RamWord => 2,
            Place::RamLong => 4,
            Place::Data
            | Place::DataWord
            | Place::DataByte
            | Place::Address
            | Place::AddressInRam
            | Place::AddressInRom
            | Place::Flags => 0,
        };
        self.ram.put(at, value, size);
        for byte in 0..u32::from(size) {
            machine.mark(at + byte, mark::FIXED);
        }
        let register = at as usize;
        match place {
            Place::Data => self.cpu.d[register] = value,
            Place::DataWord => set_low(&mut self.cpu.d[register], 0xFFFF, value),
            Place::DataByte => set_low(&mut self.cpu.d[register], 0xFF, value),
            Place::Address => self.cpu.a[register] = value,
            Place::AddressInRam => {
                let base = RAM_BASES[(mix(token.number() ^ 0x6A09_E667) % 3) as usize];
                self.cpu.a[register] = base | value & 0xFFFE;
            }
            Place::AddressInRom => self.cpu.a[register] = value & 0xFF_FFFE,
            Place::Flags => self.cpu.set_ccr(value),
            Place::RamByte | Place::RamWord | Place::RamLong => {}
        }
    }

    /// Draws everything but the registers and flags that led the parent along its edge.
    pub fn draw_near(&mut self, token: Token, pins: &Pins, machine: &mut Machine) {
        let mut random = Random::new(machine.seed, token.number(), 0xF0C0_5EED);
        self.randomise(&mut random, machine);
        machine.marks.fill(0);
        let registers = self.cpu.d.iter_mut().chain(&mut self.cpu.a);
        let parents = pins.cpu.d.iter().chain(&pins.cpu.a);
        for (index, (register, parent)) in registers.zip(parents).enumerate() {
            for byte in 0..4 {
                if pins.registers >> (4 * index + byte) & 1 != 0 {
                    set_low(register, 0xFF << (8 * byte), *parent);
                }
            }
        }
        let flags = pins.cpu.ccr();
        for (bit, flag, parent) in [
            (0, &mut self.cpu.x, flags >> 4),
            (1, &mut self.cpu.n, flags >> 3),
            (2, &mut self.cpu.z, flags >> 2),
            (3, &mut self.cpu.v, flags >> 1),
            (4, &mut self.cpu.c, flags),
        ] {
            if pins.flags >> bit & 1 != 0 {
                *flag = parent & 1;
            }
        }
    }
}

/// Replaces the bits of `mask`.
pub fn set_low(register: &mut u32, mask: u32, value: u32) {
    *register = *register & !mask | value & mask;
}
