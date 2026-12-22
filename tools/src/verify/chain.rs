//! What must hold before an instruction, from the instructions that always run just before it.

use std::collections::BTreeSet;

use ristar_translator::{EA, Insn, Mode, Op};

use super::flags::{Flags, mask};
use super::leaf::{Leaf, writes_data_register};

const LENGTH: usize = 48;
/// A byte load multiplies the possible words: past this it is not worth following.
const MOST_WORDS: usize = 64;

type Words = BTreeSet<u16>;

/// How the flags follow from the low word of a register.
#[derive(Clone, Copy)]
enum FlagsOf {
    Value { bits: u32 },
    Comparison { with: u32, bits: u32 },
}

impl FlagsOf {
    fn word(self, value: u16) -> Flags {
        match self {
            FlagsOf::Value { bits } => Flags::of_result(value.into(), bits),
            FlagsOf::Comparison { with, bits } => Flags::of_difference(with, value.into(), bits),
        }
    }
}

pub struct Known {
    /// The values the low word of each data register can have, or none when it can have any.
    words: [Option<Words>; 8],
    pub flags: Vec<Flags>,
    flags_follow: Option<(u8, FlagsOf)>,
}

impl Known {
    /// Holds on every path to `address`.
    pub fn before(leaf: &Leaf, rom: &[u8], address: i64) -> Known {
        let mut known = Known {
            words: Default::default(),
            flags: Flags::all().collect(),
            flags_follow: None,
        };
        for (insn, next) in chain(leaf, address) {
            known.run(insn, rom);
            if let (Op::Bcc, Some(condition), Some((fall, taken))) =
                (insn.op, insn.cond, branch(insn))
                && fall != taken
            {
                known.pass_branch(condition, next == taken);
            }
        }
        known
    }

    pub fn is_never_zero(&self, register: u8) -> bool {
        let words = self.words[usize::from(register)].as_ref();
        words.is_some_and(|words| !words.contains(&0))
    }

    fn word_values(&self, register: u8) -> Words {
        let words = &self.words[usize::from(register)];
        words.clone().unwrap_or_else(|| (0..=u16::MAX).collect())
    }

    fn set_words(&mut self, register: u8, words: Option<Words>) {
        self.words[usize::from(register)] = words;
        if self
            .flags_follow
            .is_some_and(|(followed, _)| followed == register)
        {
            self.flags_follow = None;
        }
    }

    fn set_flags(&mut self, flags: impl IntoIterator<Item = Flags>) {
        self.flags.clear();
        for flags in flags {
            if !self.flags.contains(&flags) {
                self.flags.push(flags);
            }
        }
        self.flags_follow = None;
    }

    fn follow(&mut self, register: u8, flags_of: FlagsOf) {
        let words = self.word_values(register);
        self.set_flags(words.into_iter().map(|word| flags_of.word(word)));
        self.flags_follow = Some((register, flags_of));
    }

    fn pass_branch(&mut self, condition: u8, taken: bool) {
        self.flags.retain(|flags| flags.meet(condition) == taken);
        if let Some((register, flags_of)) = self.flags_follow {
            let mut words = self.word_values(register);
            words.retain(|&word| flags_of.word(word).meet(condition) == taken);
            self.words[usize::from(register)] = Some(words);
        }
    }

    fn run(&mut self, insn: &Insn, rom: &[u8]) {
        let bits = if insn.size == 0 {
            16
        } else {
            u32::from(insn.size) * 8
        };
        let to_register = insn.dst.filter(|operand| operand.mode == Mode::Dreg);
        let immediate = insn.src.filter(|operand| operand.mode == Mode::Imm);
        match (insn.op, to_register, immediate) {
            (Op::Tst | Op::Cmp | Op::Cmpi, _, _) if bits <= 16 && self.compare(insn, bits) => {}
            (Op::Divu | Op::Divs, _, _) => self.divide(insn),
            (Op::Move | Op::Moveq | Op::Clr, Some(to), _) => self.load(insn, to.reg, bits, rom),
            (Op::Addq | Op::Subq | Op::Addi | Op::Subi | Op::Andi, Some(to), Some(immediate)) => {
                self.combine(insn.op, to.reg, immediate.value, bits);
            }
            _ => self.forget(insn),
        }
    }

    fn forget(&mut self, insn: &Insn) {
        for register in (0..8).filter(|&register| writes_data_register(insn, register)) {
            self.set_words(register, None);
        }
        let to_address = insn.dst.is_some_and(|operand| operand.mode == Mode::Areg);
        let keeps_flags = matches!(insn.op, Op::Addq | Op::Subq) && to_address
            || matches!(
                insn.op,
                Op::Movea | Op::Lea | Op::Pea | Op::Adda | Op::Suba | Op::Exg | Op::Movem
            )
            || matches!(insn.op, Op::Nop | Op::Bra | Op::Bcc | Op::Dbcc | Op::Jmp);
        if !keeps_flags {
            self.set_flags(Flags::all());
        }
    }

    /// Returns false for a comparison with something other than an immediate.
    fn compare(&mut self, insn: &Insn, bits: u32) -> bool {
        let immediate = insn.src.filter(|operand| operand.mode == Mode::Imm);
        let flags_of = match (insn.op, immediate) {
            (Op::Tst, _) => FlagsOf::Value { bits },
            (_, Some(with)) => FlagsOf::Comparison {
                with: with.value,
                bits,
            },
            _ => return false,
        };
        match insn.dst.or(insn.src) {
            Some(EA {
                mode: Mode::Dreg,
                reg,
                ..
            }) => self.follow(reg, flags_of),
            _ => self.set_flags((0..=mask(bits) as u16).map(|value| flags_of.word(value))),
        }
        true
    }

    /// Execution only goes on when the divisor is not zero.
    fn divide(&mut self, insn: &Insn) {
        self.forget(insn);
        if let Some(EA {
            mode: Mode::Dreg,
            reg,
            ..
        }) = insn.src
            && !writes_data_register(insn, reg)
        {
            let mut words = self.word_values(reg);
            words.remove(&0);
            self.set_words(reg, Some(words));
        }
    }

    fn load(&mut self, insn: &Insn, register: u8, bits: u32, rom: &[u8]) {
        let bits = if insn.op == Op::Moveq { 32 } else { bits };
        let source = insn.src.filter(|_| insn.op != Op::Clr);
        let exact = source.map_or(Some(0), |source| {
            (source.mode == Mode::Imm).then_some(source.value)
        });
        let loaded = match (exact, source) {
            (Some(value), _) => Some(Words::from([(value & mask(bits)) as u16])),
            (
                None,
                Some(EA {
                    mode: Mode::Dreg,
                    reg,
                    ..
                }),
            ) if bits <= 16 => {
                let words = self.word_values(reg).into_iter();
                Some(words.map(|word| word & mask(bits) as u16).collect())
            }
            (None, source) => source.and_then(|source| self.read_rom(&source, bits, rom)),
        };
        let is_known = loaded.is_some();
        let words = if bits >= 16 {
            loaded
        } else {
            self.replace_low_byte(register, loaded)
        };
        self.set_words(register, words);
        if is_known && bits <= 16 {
            self.follow(register, FlagsOf::Value { bits });
        } else if let Some(value) = exact {
            self.set_flags([Flags::of_result(value, bits)]);
        } else {
            self.set_flags(Flags::all());
        }
    }

    fn replace_low_byte(&self, register: u8, loaded: Option<Words>) -> Option<Words> {
        let old = self.words[usize::from(register)].as_ref();
        if loaded.is_none() && old.is_none_or(|old| old.len() > MOST_WORDS) {
            return None;
        }
        let loaded = loaded.unwrap_or_else(|| (0..=0xFF).collect());
        let high: Words = self
            .word_values(register)
            .iter()
            .map(|old| old & 0xFF00)
            .collect();
        Some(
            high.iter()
                .flat_map(|high| loaded.iter().map(move |low| high | low))
                .collect(),
        )
    }

    fn combine(&mut self, op: Op, register: u8, immediate: u32, bits: u32) {
        let old = self.word_values(register);
        let subtracts = matches!(op, Op::Subq | Op::Subi);
        let result = |old: u16| {
            if op == Op::Andi {
                old & immediate as u16
            } else if subtracts {
                old.wrapping_sub(immediate as u16)
            } else {
                old.wrapping_add(immediate as u16)
            }
        };
        let merged = |old: u16| {
            if bits == 8 {
                old & 0xFF00 | result(old) & 0xFF
            } else {
                result(old)
            }
        };
        self.set_words(register, Some(old.iter().map(|&old| merged(old)).collect()));
        if bits > 16 {
            self.set_flags(Flags::all());
        } else if op == Op::Andi {
            self.follow(register, FlagsOf::Value { bits });
        } else if subtracts {
            self.set_flags(
                old.iter()
                    .map(|&old| Flags::of_difference(immediate, old.into(), bits)),
            );
        } else {
            self.set_flags(
                old.iter()
                    .map(|&old| Flags::of_sum(immediate, old.into(), bits)),
            );
        }
    }

    fn read_rom(&self, source: &EA, bits: u32, rom: &[u8]) -> Option<Words> {
        let base = i64::from(source.value);
        let places: Vec<i64> = if source.mode == Mode::Pcindex && !source.xareg && !source.xlong {
            let index = self.words[usize::from(source.xreg)].as_ref()?.iter();
            index
                .map(|index| base + i64::from(index.cast_signed()))
                .collect()
        } else if matches!(source.mode, Mode::Absw | Mode::Absl | Mode::Pcdisp) {
            vec![base]
        } else {
            return None;
        };
        let read = |place: i64| {
            let place = (place & 0xFF_FFFF) as usize;
            match bits {
                8 => rom.get(place).map(|&byte| byte.into()),
                16 if place.is_multiple_of(2) => {
                    let bytes = rom.get(place..place + 2)?;
                    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
                }
                _ => None,
            }
        };
        places.into_iter().map(read).collect()
    }
}

/// Where a conditional branch goes on when it is not taken, and when it is.
pub fn branch(insn: &Insn) -> Option<(i64, i64)> {
    let target = insn.target? & 0xFF_FFFF;
    Some((insn.addr + i64::from(insn.length), target))
}

/// The instructions that always run before `address` in this order, each with the one after it.
fn chain<'a>(leaf: &Leaf<'a>, address: i64) -> Vec<(&'a Insn, i64)> {
    let mut found: Vec<(&Insn, i64)> = Vec::new();
    let mut here = address;
    while found.len() < LENGTH && here != leaf.entry {
        let mut before = leaf.predecessors(here);
        let (Some(only), None) = (before.next(), before.next()) else {
            break;
        };
        if only == address || found.iter().any(|(insn, _)| insn.addr == only) {
            break;
        }
        found.push((&leaf.insns[&only], here));
        here = only;
    }
    found.reverse();
    found
}
