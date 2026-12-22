//! Turns a random draw into a state that the original can run from, and that is likely to show a difference.

use std::collections::HashMap;

use super::case::{Place, Source};
use super::machine::{Access, Read, Reads, mark, ram_offset};
use super::random::{Random, mix};
use super::runner::Runner;
use super::state::{COUNTER_CAP, Token, set_low};
use super::trace::Pins;
use super::{cpu::Cpu, machine::Stop};

const MOST_REPAIRS: usize = 8;
const MOST_MUTATIONS: usize = 3;
const MOST_ALIGNMENTS: usize = 16;
/// One generated state in this many has two memory accesses moved onto each other, which random registers never do.
const ALIAS_SHARE: u64 = 4;
const ALIAS_ATTEMPTS: usize = 6;
/// One generated state in this many is changed so that a divisor is zero.
const DIVIDE_SHARE: u64 = 8;
const DIVIDE_ATTEMPTS: usize = 6;

/// How the state was changed after it was drawn.
#[derive(Default)]
pub struct About {
    pub repairs: usize,
    pub mutations: usize,
    pub is_aliased: bool,
    /// For each counter: whether it was too high, and whether a paired state had set it.
    pub capped: Vec<Option<bool>>,
}

/// Where the value of a divisor may be from.
enum Home {
    Register(usize),
    Ram(u32, u8),
}

impl Runner {
    /// Makes the state `token` names, or tells why the original cannot run from it.
    pub fn prepare(&mut self, token: Token, pins: Option<&Pins>) -> Result<(), Stop> {
        self.about = About::default();
        if let Some(pins) = pins {
            self.prepare_near(token, pins)?;
        } else {
            self.prepare_drawn(token)?;
        }
        let Reads {
            list, is_cut_short, ..
        } = &self.machine.reads;
        self.reads.clone_from(list);
        self.is_reads_cut_short = *is_cut_short;
        Ok(())
    }

    fn random(&self, token: Token, purpose: u64) -> Random {
        Random::new(self.machine.seed, token.number(), purpose)
    }

    fn prepare_drawn(&mut self, token: Token) -> Result<(), Stop> {
        self.start.draw(token, &mut self.machine);
        let mut random = self.random(token, 0xB0D4_A11E);
        if token.is_boundary() {
            self.mutate_registers(&mut random);
        }
        if token
            .source(&self.case)
            .is_none_or(|source| source == Source::Paired)
        {
            self.cap_counters(token);
        }
        loop {
            match self.probe() {
                Err(Stop::Fault) if self.repair(&mut random) => continue,
                result => result?,
            }
            let may_mutate = token.is_boundary() && self.about.mutations < MOST_MUTATIONS;
            if !(may_mutate && self.mutate_reads(&mut random)) {
                break;
            }
            self.about.mutations += 1;
        }
        if token.is_generated() {
            if mix(token.number() ^ 0xA11A_5EED).is_multiple_of(ALIAS_SHARE) {
                self.about.is_aliased = self.alias(token);
            }
            if (token.number() / 4).is_multiple_of(DIVIDE_SHARE) {
                self.divide_by_zero(&mut random);
            }
        }
        Ok(())
    }

    /// Draws the state, and puts the parent's bytes of RAM wherever this run reads them.
    fn prepare_near(&mut self, token: Token, pins: &Pins) -> Result<(), Stop> {
        self.start.draw_near(token, pins, &mut self.machine);
        self.cap_counters(token);
        let mut random = self.random(token, 0xA116_7EED);
        let last_read = pins.bytes.last().map_or(0, |pin| pin.event);
        let mut rounds = 0;
        let mut result;
        loop {
            self.machine.trace.start_reads(last_read + 1);
            result = self.probe();
            self.machine.trace.stop();
            if result == Err(Stop::Fault) && self.repair(&mut random) {
                rounds += 1;
                continue;
            }
            if rounds >= MOST_ALIGNMENTS || !self.apply_pins(pins) {
                break;
            }
            rounds += 1;
        }
        result
    }

    fn apply_pins(&mut self, pins: &Pins) -> bool {
        let mut is_changed = false;
        let mut pinned = HashMap::new();
        for pin in &pins.bytes {
            // From the first read that is not the parent's, the rest no longer correspond.
            let Some(read) = self.machine.trace.reads.get(pin.event) else {
                break;
            };
            let Some(offset) = ram_offset(read.address) else {
                break;
            };
            if read.place != pin.place || read.from_start >> pin.byte & 1 == 0 {
                break;
            }
            let offset = (offset + u32::from(pin.byte)) & 0xFFFF;
            if *pinned.entry(offset).or_insert(pin.value) != pin.value {
                break;
            }
            self.machine.mark(offset, mark::FIXED);
            if self.start.ram.byte(offset) != pin.value {
                self.start.ram.put_byte(offset, pin.value);
                is_changed = true;
            }
        }
        is_changed
    }

    fn cap_counters(&mut self, token: Token) {
        let sets_word = |register: u8| {
            let state = token.directed_state(&self.case).map(|(_, state)| state);
            state.into_iter().flatten().any(|constraint| {
                matches!(constraint.place, Place::Data | Place::DataWord)
                    && constraint.at == u32::from(register)
            })
        };
        let counters = self.case.counters.iter().map(|counter| {
            let register = &mut self.start.cpu.d[usize::from(counter.register)];
            let is_high = *register as u16 > COUNTER_CAP;
            if is_high {
                set_low(register, 0xFF00, 0);
            }
            is_high.then(|| sets_word(counter.register))
        });
        self.about.capped = counters.collect();
    }

    /// After a fault: the pointer that led there was probably read from RAM, so puts a valid one there.
    fn repair(&mut self, random: &mut Random) -> bool {
        let fault = self.machine.original.fault;
        let Some(fault) = fault.filter(|_| self.about.repairs < MOST_REPAIRS) else {
            return false;
        };
        for index in (0..self.machine.reads.list.len()).rev() {
            let Read {
                offset,
                size,
                value,
            } = self.machine.reads.list[index];
            let mut bytes = offset..offset + u32::from(size);
            if size == 1
                || self.machine.is_marked(offset, mark::REPAIRED)
                || bytes.any(|byte| self.machine.is_marked(byte, mark::FIXED))
            {
                continue;
            }
            let pointer = |value: u32| {
                if size == 2 {
                    value as i16 as u32
                } else {
                    value
                }
            };
            let displacement = fault.address.wrapping_sub(pointer(value));
            if i16::try_from(displacement as i32).is_err() {
                continue;
            }
            for _ in 0..16 {
                let drawn = random.word();
                let mut value = match (size, drawn >> 16 & 1) {
                    (2, _) => 0x8000 | drawn & 0x7FFF,
                    (_, 0) => 0x00FF_0000 | drawn & 0xFFFF,
                    _ => 0xFFFF_0000 | drawn & 0xFFFF,
                };
                value ^= pointer(value).wrapping_add(displacement) & 1;
                let target = ram_offset(pointer(value).wrapping_add(displacement) & !1);
                if target.is_some_and(|target| target <= 0xFFF0) {
                    self.start.ram.put(offset, value, size);
                    self.machine.mark(offset, mark::REPAIRED);
                    self.about.repairs += 1;
                    return true;
                }
            }
        }
        false
    }

    fn mutate_registers(&mut self, random: &mut Random) {
        for register in &mut self.start.cpu.d {
            let choice = random.next();
            if choice & 1 != 0 {
                continue;
            }
            let value = random.one_of(&self.case.pool);
            let mask = [0xFF, 0xFFFF, 0xFFFF_FFFF][(choice / 2 % 3) as usize];
            set_low(register, mask, value);
        }
    }

    fn mutate_reads(&mut self, random: &mut Random) -> bool {
        let mut is_changed = false;
        for index in 0..self.machine.reads.list.len() {
            let Read { offset, size, .. } = self.machine.reads.list[index];
            if self
                .machine
                .is_marked(offset, mark::MUTATED | mark::REPAIRED)
            {
                continue;
            }
            self.machine.mark(offset, mark::MUTATED);
            if random.next() & 3 != 0 {
                let value = random.one_of(&self.case.pool);
                self.start.ram.put(offset, value, size);
                is_changed = true;
            }
        }
        is_changed
    }

    /// Tries to make a write and another access overlap, and leaves the state as it was if it cannot.
    fn alias(&mut self, token: Token) -> bool {
        let before = self.machine.reads.clone();
        let accesses = &before.accesses;
        let writes: Vec<usize> = (0..accesses.len())
            .filter(|&index| accesses[index].is_write)
            .collect();
        if accesses.len() < 2 || writes.is_empty() {
            return false;
        }
        let (cpu, ram) = (self.start.cpu, self.start.ram.clone());
        let mut random = self.random(token, 0xA11A_5ED2);
        for _ in 0..ALIAS_ATTEMPTS {
            let write = random.pick(&writes);
            let other = random.below(accesses.len());
            if overlap(&accesses[write], &accesses[other]) {
                continue;
            }
            let (moved, onto) = if random.flip() {
                (write, other)
            } else {
                (other, write)
            };
            let target = overlapping_address(&accesses[moved], &accesses[onto], &mut random);
            let address = accesses[moved].address;
            let is_register_first = random.flip();
            let is_moved = is_register_first && self.move_register(address, target)
                || self.move_index(&before, moved, target, &mut random)
                || !is_register_first && self.move_register(address, target);
            if is_moved && self.probe().is_ok() {
                let now = &self.machine.reads.accesses;
                if now.len() == accesses.len() && overlap(&now[moved], &now[onto]) {
                    return true;
                }
            }
            self.start.cpu = cpu;
            self.start.ram.copy_from(&ram);
        }
        // The caller looks at what the last probe read. It succeeded before.
        let _ = self.probe();
        false
    }

    /// Moves the address register that is nearest to `address`: its operand is most likely formed from that one.
    fn move_register(&mut self, address: u32, target: u32) -> bool {
        let Cpu { a, .. } = &mut self.start.cpu;
        let near = a
            .iter_mut()
            .filter(|register| ram_offset(**register).is_some());
        let nearest = near.min_by_key(|register| distance(address, **register).abs());
        match nearest.filter(|register| distance(address, **register).abs() < 0x8000) {
            Some(register) => {
                *register = register.wrapping_add(distance(target, address) as u32);
                true
            }
            None => false,
        }
    }

    /// Takes one value read from RAM for an index: sees how far the access moves when it grows by one, and solves for
    /// the target.
    fn move_index(
        &mut self,
        before: &Reads,
        moved: usize,
        target: u32,
        random: &mut Random,
    ) -> bool {
        if before.list.is_empty() {
            return false;
        }
        let Read { offset, size, .. } = random.pick(&before.list);
        if size == 4 || self.machine.is_marked(offset, mark::REPAIRED) {
            return false;
        }
        let value = self.start.ram.get(offset, size);
        self.start.ram.put(offset, value.wrapping_add(1), size);
        let is_valid = self.probe().is_ok();
        self.start.ram.put(offset, value, size);
        let now = &self.machine.reads.accesses;
        if !is_valid || now.len() != before.accesses.len() {
            return false;
        }
        let address = before.accesses[moved].address;
        let step = distance(now[moved].address, address);
        let wanted = distance(target, address);
        if !matches!(step, 1 | 2 | 4) || wanted % step != 0 {
            return false;
        }
        let value = value.wrapping_add((wanted / step) as u32);
        self.start.ram.put(offset, value, size);
        true
    }

    /// Clears the register or RAM that a divisor seems to come from, and keeps that if the original then divides by zero.
    fn divide_by_zero(&mut self, random: &mut Random) {
        let divides = self.case.divides.iter().zip(&self.machine.reads.divisors);
        let open = divides.filter(|(divide, _)| !divide.never_by_zero);
        let reached: Vec<(u32, u16)> = open
            .filter_map(|(divide, divisor)| Some((divide.site, (*divisor)?)))
            .collect();
        if reached.is_empty() {
            return;
        }
        let (site, divisor) = random.pick(&reached);
        if divisor == 0 {
            return;
        }
        let registers = (0..8).filter(|&index| self.start.cpu.d[index] as u16 == divisor);
        let reads = self.machine.reads.list.iter().map(|read| match read.size {
            4 => (read.offset + 2, 2),
            size => (read.offset, size),
        });
        let reads =
            reads.filter(|(offset, size)| self.start.ram.get(*offset, *size) == u32::from(divisor));
        let homes = registers
            .map(Home::Register)
            .chain(reads.map(|(offset, size)| Home::Ram(offset, size)));
        let homes: Vec<Home> = homes.take(DIVIDE_ATTEMPTS).collect();
        for home in &homes {
            let old = match *home {
                Home::Register(index) => self.start.cpu.d[index],
                Home::Ram(..) => u32::from(divisor),
            };
            self.set_home(home, old & 0xFFFF_0000);
            if self.probe().is_ok() && self.divided_by_zero() == Some(site) {
                return;
            }
            self.set_home(home, old);
        }
        if !homes.is_empty() {
            // As at the end of `alias`.
            let _ = self.probe();
        }
    }

    fn set_home(&mut self, home: &Home, value: u32) {
        match *home {
            Home::Register(index) => self.start.cpu.d[index] = value,
            Home::Ram(offset, size) => self.start.ram.put(offset, value, size),
        }
    }
}

/// How far `to` is from `from` in RAM.
fn distance(to: u32, from: u32) -> i32 {
    i32::from(to.wrapping_sub(from) as i16)
}

fn overlap(one: &Access, other: &Access) -> bool {
    let gap = distance(other.address, one.address);
    gap < i32::from(one.size) && -gap < i32::from(other.size)
}

/// An address at which `moved` overlaps `onto`.
fn overlapping_address(moved: &Access, onto: &Access, random: &mut Random) -> u32 {
    let offset = if random.flip() {
        0
    } else {
        let places = usize::from(moved.size + onto.size - 1);
        random.below(places) as i32 - i32::from(moved.size - 1)
    };
    let address = onto.address.wrapping_add_signed(offset);
    if moved.size > 1 {
        address & !1
    } else {
        address
    }
}
