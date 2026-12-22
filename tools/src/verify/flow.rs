//! What each instruction needs and what it sets, so the harness can tell which bytes decided a branch.

use ristar_translator::{EA, Flow, Insn, Mode, Op};

const X: u8 = 1;
const N: u8 = 2;
const Z: u8 = 4;
const V: u8 = 8;
const C: u8 = 16;
const NZVC: u8 = N | Z | V | C;
const ALL_FLAGS: u8 = X | NZVC;
const ALL_REGISTERS: u64 = u64::MAX;
/// Any of the memory accesses of the instruction, rather than the one with this number.
const ANY_ACCESS: u8 = 0xFF;

/// Registers are one bit for each byte: d0 to d7, then a0 to a7.
#[derive(Clone, Copy, Default)]
pub struct Locations {
    pub registers: u64,
    pub flags: u8,
    pub memory: u8,
}

/// What an instruction sets from what it uses.
pub struct Step {
    pub sets: Locations,
    pub uses: Locations,
}

#[derive(Default)]
pub struct Effects {
    pub steps: Vec<Step>,
    /// What decides where it goes next, or whether it traps.
    pub decides: Locations,
    pub address_registers: u64,
    pub reads: usize,
    pub writes: usize,
}

fn registers(registers: u64) -> Locations {
    Locations {
        registers,
        ..Locations::default()
    }
}

fn flags(flags: u8) -> Locations {
    Locations {
        flags,
        ..Locations::default()
    }
}

fn memory(accesses: bool) -> Locations {
    Locations {
        memory: if accesses { ANY_ACCESS } else { 0 },
        ..Locations::default()
    }
}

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

/// The low `size` bytes of register `number`, 8 and up being the address registers.
fn register(number: u8, size: u8) -> u64 {
    ((1 << size.min(4)) - 1) << (4 * number)
}

fn data(number: u8, size: u8) -> Locations {
    registers(register(number, size))
}

fn address(number: u8) -> Locations {
    registers(register(8 + number, 4))
}

fn index_register(operand: &EA) -> u64 {
    let number = operand.xreg + 8 * u8::from(operand.xareg);
    register(number, if operand.xlong { 4 } else { 2 })
}

fn address_registers(operand: Option<EA>) -> u64 {
    operand.map_or(0, |operand| match operand.mode {
        Mode::Ind | Mode::Postinc | Mode::Predec | Mode::Disp => register(8 + operand.reg, 4),
        Mode::Index => register(8 + operand.reg, 4) | index_register(&operand),
        Mode::Pcindex => index_register(&operand),
        Mode::Dreg | Mode::Areg | Mode::Absw | Mode::Absl | Mode::Pcdisp | Mode::Imm => 0,
    })
}

fn used(operand: Option<EA>, size: u8) -> Locations {
    operand.map_or_else(Locations::default, |operand| match operand.mode {
        Mode::Imm => Locations::default(),
        Mode::Dreg => data(operand.reg, size),
        Mode::Areg => registers(register(8 + operand.reg, size.max(2))),
        Mode::Pcindex => registers(index_register(&operand)) | memory(true),
        Mode::Ind
        | Mode::Postinc
        | Mode::Predec
        | Mode::Disp
        | Mode::Index
        | Mode::Absw
        | Mode::Absl
        | Mode::Pcdisp => memory(true),
    })
}

fn set(operand: Option<EA>, size: u8) -> Locations {
    operand.map_or_else(Locations::default, |operand| match operand.mode {
        Mode::Dreg => data(operand.reg, size),
        Mode::Areg => address(operand.reg),
        Mode::Imm | Mode::Pcdisp | Mode::Pcindex => Locations::default(),
        Mode::Ind
        | Mode::Postinc
        | Mode::Predec
        | Mode::Disp
        | Mode::Index
        | Mode::Absw
        | Mode::Absl => memory(true),
    })
}

fn condition_flags(insn: &Insn) -> Locations {
    flags(match insn.cond.unwrap_or(0) {
        0 | 1 => 0,
        2 | 3 => C | Z,
        4 | 5 => C,
        6 | 7 => Z,
        8 | 9 => V,
        10 | 11 => N,
        12 | 13 => N | V,
        _ => N | V | Z,
    })
}

impl Effects {
    fn step(&mut self, sets: Locations, uses: Locations) {
        self.steps.push(Step { sets, uses });
    }

    /// The address registers that step past what they pointed at.
    fn moves(&mut self, operands: [Option<EA>; 2]) {
        for operand in operands.into_iter().flatten() {
            if matches!(operand.mode, Mode::Postinc | Mode::Predec) {
                self.step(address(operand.reg), address(operand.reg));
            }
        }
    }

    /// `movem` copies each register on its own, in order.
    fn movem(&mut self, insn: &Insn, size: u8) {
        let list = insn.extra.regs.as_deref().unwrap_or_default();
        let stores = insn.extra.to_mem == Some(true);
        for (access, &number) in (1..).zip(list) {
            let access = Locations {
                memory: access,
                ..Locations::default()
            };
            if stores {
                self.step(access, data(number, size));
            } else {
                self.step(data(number, 4), access);
            }
        }
        if stores {
            self.writes = list.len();
        } else {
            self.reads = list.len();
        }
    }

    fn shift(&mut self, insn: &Insn, size: u8) {
        let through_x = matches!(insn.op, Op::Roxl | Op::Roxr);
        let through_x = flags(if through_x { X } else { 0 });
        let shifted = set(insn.dst, size);
        if shifted.memory != 0 {
            self.step(flags(ALL_FLAGS) | memory(true), through_x | memory(true));
            return;
        }
        let count = insn.src.filter(|count| count.mode == Mode::Dreg);
        // A count of zero in a register leaves X as it was.
        let count = count.map_or_else(Locations::default, |count| data(count.reg, 1) | flags(X));
        self.step(shifted | flags(ALL_FLAGS), shifted | count | through_x);
    }

    /// The instructions that use or set all four bytes of a data register, whatever their size.
    fn whole_register(&mut self, insn: &Insn, source: Locations) {
        let target = insn.dst.map_or(0, |operand| operand.reg);
        let whole = data(target, 4);
        let used = if matches!(insn.op, Op::Mulu | Op::Muls) {
            source | data(target, 2)
        } else {
            source | whole
        };
        self.step(whole | flags(NZVC), used);
        if matches!(insn.op, Op::Divu | Op::Divs) {
            self.decides = registers(source.registers);
        }
    }

    fn pushes(&mut self, insn: &Insn) {
        let frame = address(insn.src.map_or(0, |operand| operand.reg));
        let stack = address(7);
        if insn.op == Op::Pea {
            self.step(memory(true), registers(address_registers(insn.src)));
            self.step(stack, stack);
        } else if insn.op == Op::Link {
            self.step(memory(true), frame);
            self.step(frame, stack);
            self.step(stack, stack);
        } else {
            self.step(stack, frame);
            self.step(frame, memory(true));
        }
    }

    fn movep(&mut self, insn: &Insn, size: u8) {
        if insn.extra.to_mem == Some(true) {
            let source = used(insn.src, size);
            self.step(memory(true), registers(source.registers));
        } else {
            let sets = set(insn.dst, size);
            self.step(registers(sets.registers), memory(true));
        }
    }

    pub fn of(insn: &Insn) -> Effects {
        let mut effects = Effects::default();
        let size = if insn.size == 0 { 2 } else { insn.size };
        let (source, target) = (used(insn.src, size), used(insn.dst, size));
        let both = source | target;
        let sets = set(insn.dst, size);
        let target_register = insn.dst.map_or(0, |operand| operand.reg);
        let to_address = insn.dst.is_some_and(|operand| operand.mode == Mode::Areg);
        match insn.op {
            Op::Move => {
                effects.step(sets, source);
                effects.step(flags(NZVC), source);
            }
            Op::Movea => effects.step(sets, source),
            Op::Moveq => effects.step(data(target_register, 4) | flags(NZVC), registers(0)),
            Op::Lea => effects.step(sets, registers(address_registers(insn.src))),
            Op::Clr => effects.step(sets | flags(NZVC), registers(0)),
            Op::Add | Op::Sub | Op::Addi | Op::Subi | Op::Addq | Op::Subq | Op::Adda | Op::Suba => {
                if to_address {
                    effects.step(sets, source | sets);
                } else {
                    effects.step(sets | flags(ALL_FLAGS), both);
                }
            }
            Op::And | Op::Or | Op::Eor | Op::Andi | Op::Ori | Op::Eori => {
                effects.step(sets | flags(NZVC), both);
            }
            Op::Cmpa => effects.step(flags(NZVC), source | address(target_register)),
            Op::Cmp | Op::Cmpi | Op::Cmpm => effects.step(flags(NZVC), both),
            Op::Tst => effects.step(flags(NZVC), target),
            Op::Btst => effects.step(flags(Z), both),
            Op::Bchg | Op::Bclr | Op::Bset => {
                effects.step(sets, both);
                effects.step(flags(Z), both);
            }
            Op::Neg => effects.step(sets | flags(ALL_FLAGS), target),
            Op::Not | Op::Tas => effects.step(sets | flags(NZVC), target),
            Op::Negx | Op::Nbcd | Op::Addx | Op::Subx | Op::Abcd | Op::Sbcd => {
                effects.step(sets | flags(ALL_FLAGS), both | flags(X | Z));
            }
            Op::Ext => effects.step(sets | flags(NZVC), sets),
            Op::Exg => {
                let (first, second) = (used(insn.src, 4), used(insn.dst, 4));
                effects.step(first, second);
                effects.step(second, first);
            }
            Op::Asl | Op::Asr | Op::Lsl | Op::Lsr | Op::Rol | Op::Ror | Op::Roxl | Op::Roxr => {
                effects.shift(insn, size);
            }
            Op::Mulu | Op::Muls | Op::Divu | Op::Divs | Op::Swap => {
                effects.whole_register(insn, source);
            }
            Op::Scc => effects.step(sets, condition_flags(insn)),
            Op::Dbcc => {
                let counter = data(target_register, 2);
                effects.step(counter, counter);
                effects.decides = counter | condition_flags(insn);
            }
            Op::Bcc => effects.decides = condition_flags(insn),
            Op::Jmp if insn.flow != Flow::Jump => {
                effects.decides = registers(address_registers(insn.src));
            }
            Op::Jmp | Op::Bra | Op::Nop | Op::Rts => {}
            Op::Chk => {
                let compared = source | data(target_register, 2);
                effects.step(flags(N), compared | flags(N));
                effects.decides = registers(compared.registers);
            }
            Op::Pea | Op::Link | Op::Unlk => effects.pushes(insn),
            Op::MoveToCcr => effects.step(flags(ALL_FLAGS), source),
            Op::AndiCcr | Op::OriCcr | Op::EoriCcr => {
                effects.step(flags(ALL_FLAGS), flags(ALL_FLAGS));
            }
            Op::MoveFromSr => effects.step(sets, flags(ALL_FLAGS)),
            Op::MoveUsp if insn.extra.to_usp == Some(true) => {}
            Op::MoveUsp => effects.step(sets, registers(0)),
            Op::Movep => effects.movep(insn, size),
            Op::Movem => effects.movem(insn, size),
            Op::Illegal
            | Op::OriSr
            | Op::AndiSr
            | Op::EoriSr
            | Op::MoveToSr
            | Op::Jsr
            | Op::Bsr
            | Op::Trap
            | Op::Trapv
            | Op::Reset
            | Op::Stop
            | Op::Rte
            | Op::Rtr => {
                let anything = registers(ALL_REGISTERS) | flags(ALL_FLAGS);
                effects.step(anything | memory(true), anything | memory(true));
                effects.decides = anything;
            }
        }
        if !matches!(insn.op, Op::Lea | Op::Pea | Op::Jmp) {
            effects.moves([insn.src, insn.dst]);
        }
        effects.address_registers = address_registers(insn.src) | address_registers(insn.dst);
        effects
    }
}
