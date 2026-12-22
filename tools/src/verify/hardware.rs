//! Which functions may reach the hardware ports on some caller's path.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::mem;
use std::ops::Range;

use ristar_translator::{EA, ExitKind, Insn, Mode, Op};

use super::calls::{Code, Function, operands};

const PORTS: Range<u32> = 0xA0_0000..0xE0_0000;
const SITES_SHOWN: usize = 8;

/// The kinds of address a register may hold, as a set.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Kinds(u8);

const UNKNOWN: Kinds = Kinds(1);
const MEMORY: Kinds = Kinds(2);
const HARDWARE: Kinds = Kinds(4);

impl Kinds {
    fn has(self, kind: Kinds) -> bool {
        self.0 & kind.0 != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Address {
    /// No path has brought a value here yet.
    Unreached,
    Exactly(u32),
    AnyOf(Kinds),
}

const ANYTHING: Address = Address::AnyOf(UNKNOWN);

impl Address {
    fn kinds(self) -> Kinds {
        match self {
            Address::Unreached => Kinds(0),
            Address::Exactly(value) if PORTS.contains(&(value & 0xFF_FFFF)) => HARDWARE,
            Address::Exactly(_) => MEMORY,
            Address::AnyOf(kinds) => kinds,
        }
    }

    fn or(self, other: Address) -> Address {
        match (self, other) {
            (Address::Unreached, value) | (value, Address::Unreached) => value,
            _ if self == other => self,
            _ => Address::AnyOf(Kinds(self.kinds().0 | other.kinds().0)),
        }
    }

    fn plus(self, distance: u32) -> Address {
        match self {
            Address::Exactly(value) => Address::Exactly(value.wrapping_add(distance)),
            Address::Unreached | Address::AnyOf(_) => self,
        }
    }

    /// A 32-bit index can leave memory; a 16-bit one is trusted to stay in its structure.
    fn indexed(self, long: bool) -> Address {
        if let Address::AnyOf(kinds) = self
            && long
            && kinds.has(MEMORY)
        {
            return Address::AnyOf(Kinds(kinds.0 & !MEMORY.0 | UNKNOWN.0));
        }
        self
    }
}

/// What the address registers hold. A7 is always the stack.
type Registers = [Address; 8];

const UNREACHED: Registers = with_stack([Address::Unreached; 8]);
const ANY_REGISTERS: Registers = with_stack([ANYTHING; 8]);

const fn with_stack(mut registers: Registers) -> Registers {
    registers[7] = Address::AnyOf(MEMORY);
    registers
}

fn merge(registers: &mut Registers, other: &Registers) -> bool {
    let merged = std::array::from_fn(|index| registers[index].or(other[index]));
    mem::replace(registers, merged) != merged
}

fn effective(operand: &EA, registers: &Registers) -> Address {
    let base = registers[usize::from(operand.reg)];
    match operand.mode {
        Mode::Absw | Mode::Absl | Mode::Pcdisp => Address::Exactly(operand.value),
        Mode::Ind => base,
        Mode::Disp => base.plus(operand.disp.cast_unsigned()),
        Mode::Index => base.indexed(operand.xlong),
        Mode::Dreg | Mode::Areg | Mode::Postinc | Mode::Predec | Mode::Pcindex | Mode::Imm => {
            ANYTHING
        }
    }
}

fn after(insn: &Insn, before: &Registers) -> Registers {
    let mut registers = *before;
    if insn.op == Op::Movem && insn.extra.to_mem == Some(false) {
        for &register in insn
            .extra
            .regs
            .iter()
            .flatten()
            .filter(|&&register| register >= 8)
        {
            registers[usize::from(register) - 8] = ANYTHING;
        }
    }
    if matches!(insn.op, Op::Exg | Op::Link | Op::Unlk | Op::MoveUsp) {
        for operand in operands(insn).filter(|operand| operand.mode == Mode::Areg) {
            registers[usize::from(operand.reg)] = ANYTHING;
        }
    } else if let (
        Some(source),
        Some(EA {
            mode: Mode::Areg,
            reg,
            ..
        }),
    ) = (&insn.src, insn.dst)
    {
        let old = before[usize::from(reg)];
        registers[usize::from(reg)] = match (insn.op, source.mode) {
            (Op::Cmpa, _) | (Op::Adda | Op::Suba, Mode::Dreg)
                if insn.op == Op::Cmpa || insn.size == 2 =>
            {
                old
            }
            (Op::Movea, Mode::Imm) => Address::Exactly(source.value),
            (Op::Movea, Mode::Areg) => before[usize::from(source.reg)],
            (Op::Lea, _) => effective(source, before),
            (Op::Adda | Op::Addq, Mode::Imm) => old.plus(source.value),
            (Op::Suba | Op::Subq, Mode::Imm) => old.plus(source.value.wrapping_neg()),
            _ => ANYTHING,
        };
    }
    with_stack(registers)
}

/// The address registers `insn` changes, one bit each.
fn changed_by(insn: &Insn) -> u8 {
    let restored = insn
        .extra
        .regs
        .iter()
        .flatten()
        .filter(|_| insn.extra.to_mem == Some(false));
    let restored = restored.filter_map(|register| register.checked_sub(8));
    let exchanges = matches!(insn.op, Op::Exg | Op::Link | Op::Unlk);
    let operands = operands(insn).filter(|operand| {
        let is_result = insn.dst.as_ref() == Some(*operand) && insn.op != Op::Cmpa;
        matches!(operand.mode, Mode::Postinc | Mode::Predec)
            || (operand.mode == Mode::Areg && (exchanges || is_result))
    });
    restored
        .chain(operands.map(|operand| operand.reg))
        .fold(0, |bits, register| bits | 1 << register)
}

struct Access {
    site: i64,
    kind: Kinds,
    why: String,
}

fn access(insn: &Insn, registers: &Registers) -> Option<Access> {
    if matches!(insn.op, Op::Lea | Op::Pea | Op::Jmp | Op::Jsr) {
        return None;
    }
    let found = |kind, why| {
        Some(Access {
            site: insn.addr,
            kind,
            why,
        })
    };
    let mut unknown = None;
    for operand in operands(insn) {
        let register = operand.reg;
        let address = match operand.mode {
            Mode::Absw | Mode::Absl => {
                if Address::Exactly(operand.value).kinds() == HARDWARE {
                    let port = operand.value & 0xFF_FFFF;
                    return found(HARDWARE, format!("absolute {port:06X}"));
                }
                continue;
            }
            // Only the modes with a displacement have one that is not zero.
            Mode::Ind | Mode::Postinc | Mode::Predec | Mode::Disp | Mode::Index => {
                registers[usize::from(register)].plus(operand.disp.cast_unsigned())
            }
            Mode::Dreg | Mode::Areg | Mode::Pcdisp | Mode::Pcindex | Mode::Imm => continue,
        };
        let kinds = address.kinds();
        if let (Address::Exactly(value), HARDWARE) = (address, kinds) {
            return found(HARDWARE, format!("a{register}={:06X}", value & 0xFF_FFFF));
        }
        if kinds.has(HARDWARE) {
            return found(
                HARDWARE,
                format!("a{register}=a hardware address from a caller"),
            );
        }
        if kinds.has(UNKNOWN) || kinds == Kinds(0) {
            unknown = found(UNKNOWN, format!("a{register} not proven RAM or ROM"));
        }
    }
    unknown
}

pub struct Verdict {
    accesses: Vec<Access>,
}

impl fmt::Display for Verdict {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reaches = self.accesses.iter().find(|access| access.kind == HARDWARE);
        let Some(deciding) = reaches.or(self.accesses.first()) else {
            return write!(out, "no");
        };
        let sites = self.accesses.iter().take(SITES_SHOWN);
        let sites: Vec<String> = sites.map(|access| format!("{:06X}", access.site)).collect();
        let answer = if reaches.is_some() { "yes" } else { "unknown" };
        write!(
            out,
            "{answer}:{}({})",
            sites.join(","),
            deciding.why.replace(' ', "_")
        )
    }
}

struct Flow<'a> {
    code: &'a Code<'a>,
    /// The address registers each function changes, its callees included.
    changed: BTreeMap<i64, u8>,
    callers: BTreeMap<i64, BTreeSet<i64>>,
    at_entry: BTreeMap<i64, Registers>,
    at_return: BTreeMap<i64, Registers>,
    pending: BTreeSet<i64>,
}

impl<'a> Flow<'a> {
    fn new(code: &'a Code) -> Flow<'a> {
        let entry_registers = |entry: &i64| {
            if code.entered_from_anywhere.contains(entry) {
                ANY_REGISTERS
            } else {
                UNREACHED
            }
        };
        let entries = || code.functions.keys().copied();
        let mut flow = Flow {
            code,
            changed: BTreeMap::new(),
            callers: BTreeMap::new(),
            at_entry: entries()
                .map(|entry| (entry, entry_registers(&entry)))
                .collect(),
            at_return: entries()
                .map(|entry| (entry, [Address::Unreached; 8]))
                .collect(),
            pending: entries().collect(),
        };
        for (&entry, function) in &code.functions {
            let insns = function.insns.values().filter(|_| !function.ram);
            flow.changed
                .insert(entry, insns.fold(0, |bits, insn| bits | changed_by(insn)));
            for callee in function
                .calls
                .iter()
                .flat_map(|(&site, &call)| code.callees(site, call))
            {
                flow.callers.entry(callee).or_default().insert(entry);
            }
        }
        while flow.add_changes_of_callees() {}
        flow
    }

    fn add_changes_of_callees(&mut self) -> bool {
        let mut any = false;
        for (entry, function) in &self.code.functions {
            let calls = function.calls.iter();
            let bits = calls.fold(0, |bits, (&site, &call)| {
                bits | self.changed_by_call(site, call)
            });
            let old = self.changed[entry];
            any |= old | bits != old;
            self.changed.insert(*entry, old | bits);
        }
        any
    }

    fn changed_by_call(&self, site: i64, call: Option<i64>) -> u8 {
        if call.is_none() && self.code.may_go_anywhere(site) {
            return u8::MAX;
        }
        let callees = self.code.callees(site, call).into_iter();
        callees.fold(0, |bits, callee| {
            bits | self.changed.get(&callee).copied().unwrap_or(u8::MAX)
        })
    }

    fn enter(&mut self, target: i64, registers: &Registers) {
        if let Some(known) = self.at_entry.get_mut(&target)
            && merge(known, &with_stack(*registers))
        {
            self.pending.insert(target);
        }
    }

    fn after_call(&self, site: i64, call: Option<i64>, before: &Registers) -> Registers {
        if call.is_none() && self.code.may_go_anywhere(site) {
            return ANY_REGISTERS;
        }
        let changed = self.changed_by_call(site, call);
        let callees = self.code.callees(site, call);
        let plain = callees
            .iter()
            .all(|&callee| self.code.returns_plainly(callee));
        with_stack(std::array::from_fn(|register| {
            if changed & 1 << register == 0 {
                return before[register];
            }
            let returned = callees
                .iter()
                .filter(|_| plain)
                .map(|callee| self.at_return[callee][register]);
            let returned = returned.fold(Address::Unreached, Address::or);
            if returned == Address::Unreached {
                ANYTHING
            } else {
                returned
            }
        }))
    }

    /// Follows every path of a function and passes what it finds to the functions it enters.
    fn run(&mut self, entry: i64, function: &Function) -> BTreeMap<i64, Registers> {
        let mut at = BTreeMap::from([(entry, self.at_entry[&entry])]);
        let mut work = vec![entry];
        while let Some(address) = work.pop() {
            let before = at[&address];
            let mut registers = after(&function.insns[&address], &before);
            if let Some(&call) = function.calls.get(&address) {
                for callee in self.code.callees(address, call) {
                    self.enter(callee, &before);
                }
                registers = self.after_call(address, call, &registers);
            }
            for exit in function.exits.get(&address).into_iter().flatten() {
                if exit.kind == ExitKind::Return(Op::Rts)
                    && self
                        .at_return
                        .get_mut(&entry)
                        .is_some_and(|known| merge(known, &before))
                {
                    self.pending
                        .extend(self.callers.get(&entry).into_iter().flatten());
                }
                for target in self.code.left_to(exit) {
                    self.enter(target, &registers);
                }
            }
            for &next in function.successors.get(&address).into_iter().flatten() {
                let is_new = !at.contains_key(&next);
                if merge(at.entry(next).or_insert(registers), &registers) || is_new {
                    work.push(next);
                }
            }
        }
        at
    }
}

pub fn verdicts(code: &Code) -> BTreeMap<i64, Verdict> {
    let mut flow = Flow::new(code);
    let mut reached = BTreeMap::new();
    while !flow.pending.is_empty() {
        for entry in mem::take(&mut flow.pending) {
            let function = &code.functions[&entry];
            if !function.ram {
                reached.insert(entry, flow.run(entry, function));
            }
        }
    }
    let functions = code.functions.iter();
    functions
        .map(|(&entry, function)| {
            let Some(reached) = reached.get(&entry) else {
                let why = "RAM code".to_string();
                return (
                    entry,
                    Verdict {
                        accesses: vec![Access {
                            site: entry,
                            kind: UNKNOWN,
                            why,
                        }],
                    },
                );
            };
            let insns = function.insns.iter();
            let accesses = insns.filter_map(|(address, insn)| {
                access(insn, reached.get(address).unwrap_or(&ANY_REGISTERS))
            });
            (
                entry,
                Verdict {
                    accesses: accesses.collect(),
                },
            )
        })
        .collect()
}
