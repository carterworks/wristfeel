//! Runs instructions on a machine of which only some bits are known.

use ristar_translator::{EA, Insn, Mode, Op};

use super::calls::operands;
use super::flags::{Flags, mask};

const RAM: u32 = 0xE0_0000;
const ROM_END: u32 = 0x40_0000;

/// The original faults here, so no valid run gets any further.
pub struct Fault;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Value {
    bits: u32,
    known: u32,
}

const UNKNOWN: Value = Value { bits: 0, known: 0 };

impl Value {
    fn exactly(bits: u32) -> Value {
        Value {
            bits,
            known: u32::MAX,
        }
    }

    pub fn low(self, width: u32) -> Option<u32> {
        (self.known & mask(width) == mask(width)).then_some(self.bits & mask(width))
    }

    pub fn with_low(self, low: Value, width: u32) -> Value {
        let mask = mask(width);
        Value {
            bits: self.bits & !mask | low.bits & mask,
            known: self.known & !mask | low.known & mask,
        }
    }

    fn sign_extended(self, width: u32) -> Value {
        let shift = 32 - width;
        self.low(width).map_or(UNKNOWN, |low| {
            Value::exactly(((low << shift).cast_signed() >> shift).cast_unsigned())
        })
    }

    fn join(self, other: Value) -> Value {
        let known = self.known & other.known & !(self.bits ^ other.bits);
        Value {
            bits: self.bits & known,
            known,
        }
    }

    /// Whether a bit is set, when it is known.
    fn bit(self, number: u32) -> Option<bool> {
        (self.known >> number & 1 != 0).then_some(self.bits >> number & 1 != 0)
    }

    pub fn may_be_zero(self, width: u32) -> bool {
        self.bits & self.known & mask(width) == 0
    }

    fn and(self, other: Value) -> Value {
        let zeros = self.known & !self.bits | other.known & !other.bits;
        let bits = self.bits & other.bits;
        Value {
            bits,
            known: self.known & other.known | zeros,
        }
    }

    fn or(self, other: Value) -> Value {
        let bits = self.bits | other.bits;
        Value {
            bits,
            known: self.known & other.known | bits,
        }
    }

    fn xor(self, other: Value) -> Value {
        let known = self.known & other.known;
        Value {
            bits: (self.bits ^ other.bits) & known,
            known,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct KnownFlags {
    x: Option<bool>,
    n: Option<bool>,
    z: Option<bool>,
    v: Option<bool>,
    c: Option<bool>,
}

const NO_FLAGS: KnownFlags = KnownFlags {
    x: None,
    n: None,
    z: None,
    v: None,
    c: None,
};

#[derive(Clone, PartialEq, Eq)]
pub struct Machine {
    /// D0-D7, then A0-A7.
    registers: [Value; 16],
    flags: KnownFlags,
}

/// Where an operand is, its address computed.
#[derive(Clone, Copy)]
enum Place {
    Register(usize),
    Memory(u32),
    SomewhereInMemory,
    Immediate(u32),
}

fn address_register(number: u8) -> usize {
    8 + usize::from(number)
}

impl Machine {
    pub fn unknown() -> Machine {
        Machine {
            registers: [UNKNOWN; 16],
            flags: NO_FLAGS,
        }
    }

    pub fn join(&self, other: &Machine) -> Machine {
        let join = |a: Option<bool>, b| a.filter(|_| a == b);
        let (a, b) = (&self.flags, &other.flags);
        Machine {
            registers: std::array::from_fn(|index| {
                self.registers[index].join(other.registers[index])
            }),
            flags: KnownFlags {
                x: join(a.x, b.x),
                n: join(a.n, b.n),
                z: join(a.z, b.z),
                v: join(a.v, b.v),
                c: join(a.c, b.c),
            },
        }
    }

    /// Whether every state `other` stands for is one of these.
    pub fn covers(&self, other: &Machine) -> bool {
        self.join(other) == *self
    }

    pub fn data(&mut self, register: u8) -> &mut Value {
        &mut self.registers[usize::from(register)]
    }

    /// The ways a branch on `condition` can go.
    pub fn outcomes(&self, condition: u8) -> Vec<bool> {
        let KnownFlags { n, z, v, c, .. } = self.flags;
        let fits = |known: Option<bool>, flag| known.is_none_or(|known| known == flag);
        let possible = Flags::all().filter(|flags| {
            fits(n, flags.n) && fits(z, flags.z) && fits(v, flags.v) && fits(c, flags.c)
        });
        let mut outcomes: Vec<bool> = possible.map(|flags| flags.meet(condition)).collect();
        outcomes.sort_unstable();
        outcomes.dedup();
        outcomes
    }

    /// The decrement of DBcc. Returns each answer there is to whether that ends the loop.
    pub fn count_down(&mut self, register: u8) -> Vec<bool> {
        let register = self.data(register);
        let counter = register
            .low(16)
            .map(|counter| counter.wrapping_sub(1) & 0xFFFF);
        *register = register.with_low(counter.map_or(UNKNOWN, Value::exactly), 16);
        counter.map_or_else(|| vec![true, false], |counter| vec![counter == 0xFFFF])
    }

    fn index(&self, operand: &EA) -> Option<u32> {
        let register = usize::from(operand.xreg) + if operand.xareg { 8 } else { 0 };
        let value = self.registers[register];
        if operand.xlong {
            value
        } else {
            value.sign_extended(16)
        }
        .low(32)
    }

    fn address(&self, operand: &EA) -> Option<u32> {
        let base = self.registers[address_register(operand.reg)].low(32);
        let displacement = operand.disp.cast_unsigned();
        match operand.mode {
            Mode::Absw | Mode::Absl | Mode::Pcdisp => Some(operand.value),
            Mode::Pcindex => Some(operand.value.wrapping_add(self.index(operand)?)),
            Mode::Index => Some(
                base?
                    .wrapping_add(displacement)
                    .wrapping_add(self.index(operand)?),
            ),
            Mode::Disp => Some(base?.wrapping_add(displacement)),
            Mode::Dreg | Mode::Areg | Mode::Imm => None,
            Mode::Ind | Mode::Postinc | Mode::Predec => base,
        }
    }

    /// Computes the address of an operand of `bytes` bytes, stepping its register.
    fn locate(&mut self, operand: &EA, bytes: u32) -> Place {
        let register = address_register(operand.reg);
        let step = if bytes == 1 && operand.reg == 7 {
            2
        } else {
            bytes
        };
        let mut address = self.address(operand);
        match operand.mode {
            Mode::Dreg => return Place::Register(operand.reg.into()),
            Mode::Areg => return Place::Register(register),
            Mode::Imm => return Place::Immediate(operand.value),
            Mode::Predec => {
                address = address.map(|address| address.wrapping_sub(step));
                self.registers[register] = address.map_or(UNKNOWN, Value::exactly);
            }
            Mode::Postinc => {
                self.registers[register] = address.map_or(UNKNOWN, |address| {
                    Value::exactly(address.wrapping_add(step))
                });
            }
            Mode::Ind
            | Mode::Disp
            | Mode::Index
            | Mode::Absw
            | Mode::Absl
            | Mode::Pcdisp
            | Mode::Pcindex => {}
        }
        address.map_or(Place::SomewhereInMemory, Place::Memory)
    }

    fn load(&self, place: Place, bytes: u32, rom: &[u8]) -> Result<Value, Fault> {
        let address = match place {
            Place::Register(register) => return Ok(self.registers[register]),
            Place::Immediate(value) => return Ok(Value::exactly(value)),
            Place::SomewhereInMemory => return Ok(UNKNOWN),
            Place::Memory(address) => address & 0xFF_FFFF,
        };
        if (bytes > 1 && address & 1 != 0) || (ROM_END..RAM).contains(&address) {
            return Err(Fault);
        }
        if address >= RAM {
            return Ok(UNKNOWN);
        }
        let byte = |address: u32| u32::from(rom.get(address as usize).copied().unwrap_or(0xFF));
        Ok(Value::exactly(
            (address..address + bytes).fold(0, |value, address| value << 8 | byte(address)),
        ))
    }

    fn store(&mut self, place: Place, bytes: u32, value: Value) -> Result<(), Fault> {
        match place {
            Place::Register(register) => {
                self.registers[register] = self.registers[register].with_low(value, bytes * 8);
            }
            Place::Memory(address) => {
                let address = address & 0xFF_FFFF;
                if address < RAM || (bytes > 1 && address & 1 != 0) {
                    return Err(Fault);
                }
            }
            Place::SomewhereInMemory | Place::Immediate(_) => {}
        }
        Ok(())
    }

    pub fn read(&mut self, operand: Option<EA>, bytes: u32, rom: &[u8]) -> Result<Value, Fault> {
        operand.map_or(Ok(UNKNOWN), |operand| {
            let place = self.locate(&operand, bytes);
            self.load(place, bytes, rom)
        })
    }

    fn set_result_flags(&mut self, result: Value, width: u32) {
        self.flags.n = result.bit(width - 1);
        self.flags.z = result
            .low(width)
            .map_or((!result.may_be_zero(width)).then_some(false), |low| {
                Some(low == 0)
            });
        self.flags.v = Some(false);
        self.flags.c = Some(false);
    }

    /// Destination plus or minus source, with the flags it sets except X.
    fn arithmetic(
        &mut self,
        source: Value,
        destination: Value,
        width: u32,
        subtract: bool,
    ) -> Value {
        let x = self.flags.x;
        self.flags = KnownFlags { x, ..NO_FLAGS };
        let (Some(source), Some(destination)) = (source.low(width), destination.low(width)) else {
            return UNKNOWN;
        };
        let (flags, result) = if subtract {
            (
                Flags::of_difference(source, destination, width),
                destination.wrapping_sub(source),
            )
        } else {
            (
                Flags::of_sum(source, destination, width),
                destination.wrapping_add(source),
            )
        };
        let Flags { n, z, v, c } = flags;
        self.flags = KnownFlags {
            x,
            n: Some(n),
            z: Some(z),
            v: Some(v),
            c: Some(c),
        };
        Value::exactly(result)
    }

    /// Runs one instruction that does not branch.
    pub fn run(&mut self, insn: &Insn, rom: &[u8]) -> Result<(), Fault> {
        let bytes = if insn.size == 0 {
            2
        } else {
            u32::from(insn.size)
        };
        let to_address = insn.dst.is_some_and(|operand| operand.mode == Mode::Areg);
        match insn.op {
            Op::Nop => {}
            Op::Movea | Op::Lea | Op::Pea | Op::Adda | Op::Suba | Op::Cmpa => {
                return self.run_on_address(insn, bytes, rom);
            }
            Op::Addq | Op::Subq if to_address => return self.run_on_address(insn, bytes, rom),
            Op::Add | Op::Addi | Op::Addq | Op::Sub | Op::Subi | Op::Subq | Op::Neg => {
                self.add_or_subtract(insn, bytes, rom)?;
            }
            Op::Moveq | Op::Move | Op::Clr | Op::Tst | Op::Not => {
                self.move_or_test(insn, bytes, rom)?;
            }
            Op::Cmp | Op::Cmpi => {
                let source = self.read(insn.src, bytes, rom)?;
                let destination = self.read(insn.dst, bytes, rom)?;
                self.arithmetic(source, destination, bytes * 8, true);
            }
            Op::And | Op::Andi | Op::Or | Op::Ori | Op::Eor | Op::Eori => {
                self.logic(insn, bytes, rom)?;
            }
            Op::Lsl | Op::Lsr | Op::Asl | Op::Asr => self.shift(insn, bytes, rom)?,
            Op::Btst | Op::Bset | Op::Bclr | Op::Bchg => self.bit(insn, rom)?,
            Op::Ext
            | Op::Swap
            | Op::Mulu
            | Op::Muls
            | Op::Divu
            | Op::Divs
            | Op::Scc
            | Op::Rol
            | Op::Ror
            | Op::Roxl
            | Op::Roxr
            | Op::Addx
            | Op::Subx
            | Op::Negx
            | Op::Abcd
            | Op::Sbcd
            | Op::Nbcd
            | Op::Tas
            | Op::Cmpm
            | Op::Chk
            | Op::MoveFromSr
            | Op::MoveToCcr
            | Op::OriCcr
            | Op::AndiCcr
            | Op::EoriCcr => self.forget_operands(insn),
            Op::Exg
            | Op::Movem
            | Op::Illegal
            | Op::OriSr
            | Op::AndiSr
            | Op::EoriSr
            | Op::MoveToSr
            | Op::MoveUsp
            | Op::Movep
            | Op::Link
            | Op::Unlk
            | Op::Reset
            | Op::Stop
            | Op::Trap
            | Op::Trapv
            | Op::Jsr
            | Op::Jmp
            | Op::Bsr
            | Op::Bra
            | Op::Bcc
            | Op::Dbcc
            | Op::Rts
            | Op::Rte
            | Op::Rtr => *self = Machine::unknown(),
        }
        Ok(())
    }

    fn write(&mut self, operand: Option<EA>, bytes: u32, value: Value) -> Result<(), Fault> {
        let place = operand.map_or(Place::SomewhereInMemory, |operand| {
            self.locate(&operand, bytes)
        });
        self.store(place, bytes, value)
    }

    /// Replaces the destination by what `change` makes of it, its address computed once.
    fn modify(
        &mut self,
        operand: Option<EA>,
        bytes: u32,
        rom: &[u8],
        change: impl FnOnce(&mut Machine, Value) -> Value,
    ) -> Result<(), Fault> {
        let place = operand.map_or(Place::SomewhereInMemory, |operand| {
            self.locate(&operand, bytes)
        });
        let old = self.load(place, bytes, rom)?;
        let new = change(self, old);
        self.store(place, bytes, new)
    }

    fn run_on_address(&mut self, insn: &Insn, bytes: u32, rom: &[u8]) -> Result<(), Fault> {
        if insn.op == Op::Pea {
            let stack = self.registers[15].low(32);
            self.registers[15] =
                stack.map_or(UNKNOWN, |stack| Value::exactly(stack.wrapping_sub(4)));
            return Ok(());
        }
        let register = address_register(insn.dst.map_or(0, |operand| operand.reg));
        if insn.op == Op::Lea {
            let address = insn.src.and_then(|operand| self.address(&operand));
            self.registers[register] = address.map_or(UNKNOWN, Value::exactly);
            return Ok(());
        }
        let is_quick = matches!(insn.op, Op::Addq | Op::Subq);
        let mut source = self.read(insn.src, bytes, rom)?;
        if bytes == 2 && !is_quick {
            source = source.sign_extended(16);
        }
        if insn.op == Op::Movea {
            self.registers[register] = source;
            return Ok(());
        }
        let flags = self.flags;
        let subtract = matches!(insn.op, Op::Suba | Op::Subq | Op::Cmpa);
        let result = self.arithmetic(source, self.registers[register], 32, subtract);
        if insn.op != Op::Cmpa {
            self.registers[register] = result;
            self.flags = flags;
        }
        Ok(())
    }

    fn add_or_subtract(&mut self, insn: &Insn, bytes: u32, rom: &[u8]) -> Result<(), Fault> {
        let source = self.read(insn.src, bytes, rom)?;
        let subtract = matches!(insn.op, Op::Sub | Op::Subi | Op::Subq | Op::Neg);
        self.modify(insn.dst, bytes, rom, |machine, old| {
            let (source, old) = if insn.op == Op::Neg {
                (old, Value::exactly(0))
            } else {
                (source, old)
            };
            let result = machine.arithmetic(source, old, bytes * 8, subtract);
            machine.flags.x = machine.flags.c;
            result
        })
    }

    fn move_or_test(&mut self, insn: &Insn, bytes: u32, rom: &[u8]) -> Result<(), Fault> {
        let width = if insn.op == Op::Moveq { 32 } else { bytes * 8 };
        if insn.op == Op::Not {
            return self.modify(insn.dst, bytes, rom, |machine, old| {
                let result = Value {
                    bits: !old.bits & old.known,
                    ..old
                };
                machine.set_result_flags(result, width);
                result
            });
        }
        let value = if insn.op == Op::Clr {
            Value::exactly(0)
        } else {
            // TST has only a destination, and the moves have a source.
            self.read(insn.src.or(insn.dst), bytes, rom)?
        };
        if insn.op != Op::Tst {
            self.write(insn.dst, width / 8, value)?;
        }
        self.set_result_flags(value, width);
        Ok(())
    }

    fn logic(&mut self, insn: &Insn, bytes: u32, rom: &[u8]) -> Result<(), Fault> {
        let source = self.read(insn.src, bytes, rom)?;
        self.modify(insn.dst, bytes, rom, |machine, old| {
            let result = if matches!(insn.op, Op::And | Op::Andi) {
                old.and(source)
            } else if matches!(insn.op, Op::Or | Op::Ori) {
                old.or(source)
            } else {
                old.xor(source)
            };
            machine.set_result_flags(result, bytes * 8);
            result
        })
    }

    fn shift(&mut self, insn: &Insn, bytes: u32, rom: &[u8]) -> Result<(), Fault> {
        let width = bytes * 8;
        let count = match insn.src {
            None => Some(1),
            Some(EA {
                mode: Mode::Imm,
                value,
                ..
            }) => Some(value & 63),
            Some(register) => self.data(register.reg).low(6),
        };
        self.modify(insn.dst, bytes, rom, |machine, old| {
            let Some(count) = count else {
                machine.flags = NO_FLAGS;
                return UNKNOWN;
            };
            let old = Value {
                bits: old.bits & mask(width),
                known: old.known & mask(width),
            };
            let (result, carry, overflow) = shifted(insn.op, old, width, count);
            machine.set_result_flags(result, width);
            machine.flags.v = overflow;
            if count > 0 {
                machine.flags.c = carry;
                machine.flags.x = carry;
            }
            result
        })
    }

    fn bit(&mut self, insn: &Insn, rom: &[u8]) -> Result<(), Fault> {
        let to_register = insn.dst.is_some_and(|operand| operand.mode == Mode::Dreg);
        let (bytes, bits) = if to_register { (4, 32) } else { (1, 8) };
        let number = match insn.src {
            Some(EA {
                mode: Mode::Imm,
                value,
                ..
            }) => Some(value),
            Some(register) => self.data(register.reg).low(8),
            None => None,
        };
        let number = number.map(|number| number % bits);
        if insn.op == Op::Btst {
            let value = self.read(insn.dst, bytes, rom)?;
            self.flags.z = number.and_then(|number| value.bit(number)).map(|bit| !bit);
            return Ok(());
        }
        self.modify(insn.dst, bytes, rom, |machine, old| {
            machine.flags.z = number.and_then(|number| old.bit(number)).map(|bit| !bit);
            let Some(bit) = number.map(|number| 1 << number) else {
                return UNKNOWN;
            };
            if insn.op == Op::Bset {
                old.or(Value::exactly(bit))
            } else if insn.op == Op::Bclr {
                old.and(Value::exactly(!bit))
            } else {
                old.xor(Value::exactly(bit))
            }
        })
    }

    /// For an instruction that changes only its operands and the flags, but whose result is not modelled.
    fn forget_operands(&mut self, insn: &Insn) {
        self.flags = NO_FLAGS;
        for operand in operands(insn) {
            if matches!(operand.mode, Mode::Postinc | Mode::Predec) {
                self.registers[address_register(operand.reg)] = UNKNOWN;
            }
        }
        if let Some(register) = insn.dst.filter(|operand| operand.mode == Mode::Dreg) {
            *self.data(register.reg) = UNKNOWN;
        }
    }
}

/// The result of a shift, the last bit out and the overflow flag.
fn shifted(
    op: Op,
    mut value: Value,
    width: u32,
    count: u32,
) -> (Value, Option<bool>, Option<bool>) {
    let mut out = Some(false);
    let mut overflow = Some(false);
    let top = 1 << (width - 1);
    for _ in 0..count {
        if matches!(op, Op::Lsl | Op::Asl) {
            out = value.bit(width - 1);
            value = Value {
                bits: value.bits << 1 & mask(width),
                known: (value.known << 1 | 1) & mask(width),
            };
            let changes_sign = out.zip(value.bit(width - 1)).map(|(old, new)| old != new);
            if op == Op::Asl && overflow != Some(true) && changes_sign != Some(false) {
                overflow = changes_sign;
            }
        } else {
            out = value.bit(0);
            let sign = if op == Op::Asr {
                Value {
                    bits: value.bits & top,
                    known: value.known & top,
                }
            } else {
                Value {
                    bits: 0,
                    known: top,
                }
            };
            value = Value {
                bits: value.bits >> 1 | sign.bits,
                known: value.known >> 1 | sign.known,
            };
        }
    }
    (value, out, overflow)
}
