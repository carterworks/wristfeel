//! What each instruction needs and what it sets, so the harness can tell which bytes decided a branch.

use ristar_dev::compare::case::{ALL_ACCESSES, Effects, Locations};
use ristar_translator::{EA, Flow, Insn, Mode, Op};

const X: u8 = 1;
const N: u8 = 2;
const Z: u8 = 4;
const V: u8 = 8;
const C: u8 = 16;
const NZVC: u8 = N | Z | V | C;
const ALL_FLAGS: u8 = X | NZVC;
const ALL_REGISTERS: u64 = u64::MAX;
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
        memory: if accesses { ALL_ACCESSES } else { 0 },
        ..Locations::default()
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

/// The address registers that step past what they pointed at.
fn moves(effects: &mut Effects, operands: [Option<EA>; 2]) {
    for operand in operands.into_iter().flatten() {
        if matches!(operand.mode, Mode::Postinc | Mode::Predec) {
            effects.step(address(operand.reg), address(operand.reg));
        }
    }
}

/// `movem` copies each register on its own, in order.
fn movem(effects: &mut Effects, insn: &Insn, size: u8) {
    let list = insn.extra.regs.as_deref().unwrap_or_default();
    let stores = insn.extra.to_mem == Some(true);
    for (access, &number) in (1..).zip(list) {
        let access = Locations {
            memory: access,
            ..Locations::default()
        };
        if stores {
            effects.step(access, data(number, size));
        } else {
            effects.step(data(number, 4), access);
        }
    }
    if stores {
        effects.writes = list.len();
    } else {
        effects.reads = list.len();
    }
}

fn shift(effects: &mut Effects, insn: &Insn, size: u8) {
    let through_x = matches!(insn.op, Op::Roxl | Op::Roxr);
    let through_x = flags(if through_x { X } else { 0 });
    let shifted = set(insn.dst, size);
    if shifted.memory != 0 {
        effects.step(flags(ALL_FLAGS) | memory(true), through_x | memory(true));
        return;
    }
    let count = insn.src.filter(|count| count.mode == Mode::Dreg);
    // A count of zero in a register leaves X as it was.
    let count = count.map_or_else(Locations::default, |count| data(count.reg, 1) | flags(X));
    effects.step(shifted | flags(ALL_FLAGS), shifted | count | through_x);
}

/// The instructions that use or set all four bytes of a data register, whatever their size.
fn whole_register(effects: &mut Effects, insn: &Insn, source: Locations) {
    let target = insn.dst.map_or(0, |operand| operand.reg);
    let whole = data(target, 4);
    let used = if matches!(insn.op, Op::Mulu | Op::Muls) {
        source | data(target, 2)
    } else {
        source | whole
    };
    effects.step(whole | flags(NZVC), used);
    if matches!(insn.op, Op::Divu | Op::Divs) {
        effects.decides = registers(source.registers);
    }
}

fn pushes(effects: &mut Effects, insn: &Insn) {
    let frame = address(insn.src.map_or(0, |operand| operand.reg));
    let stack = address(7);
    if insn.op == Op::Pea {
        effects.step(memory(true), registers(address_registers(insn.src)));
        effects.step(stack, stack);
    } else if insn.op == Op::Link {
        effects.step(memory(true), frame);
        effects.step(frame, stack);
        effects.step(stack, stack);
    } else {
        effects.step(stack, frame);
        effects.step(frame, memory(true));
    }
}

fn movep(effects: &mut Effects, insn: &Insn, size: u8) {
    if insn.extra.to_mem == Some(true) {
        let source = used(insn.src, size);
        effects.step(memory(true), registers(source.registers));
    } else {
        let sets = set(insn.dst, size);
        effects.step(registers(sets.registers), memory(true));
    }
}

pub fn effects(insn: &Insn) -> Effects {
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
            shift(&mut effects, insn, size);
        }
        Op::Mulu | Op::Muls | Op::Divu | Op::Divs | Op::Swap => {
            whole_register(&mut effects, insn, source);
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
        Op::Pea | Op::Link | Op::Unlk => pushes(&mut effects, insn),
        Op::MoveToCcr => effects.step(flags(ALL_FLAGS), source),
        Op::AndiCcr | Op::OriCcr | Op::EoriCcr => {
            effects.step(flags(ALL_FLAGS), flags(ALL_FLAGS));
        }
        Op::MoveFromSr => effects.step(sets, flags(ALL_FLAGS)),
        Op::MoveUsp if insn.extra.to_usp == Some(true) => {}
        Op::MoveUsp => effects.step(sets, registers(0)),
        Op::Movep => movep(&mut effects, insn, size),
        Op::Movem => movem(&mut effects, insn, size),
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
        moves(&mut effects, [insn.src, insn.dst]);
    }
    effects.address_registers = address_registers(insn.src) | address_registers(insn.dst);
    effects
}
