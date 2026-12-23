//! The processor's state, laid out as `struct cpu` in what the translator declares.

use std::fmt::Write;
use std::mem::{offset_of, size_of};

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Cpu {
    pub d: [u32; 8],
    pub a: [u32; 8],
    pub pc: u32,
    pub usp: u32,
    pub x: u8,
    pub n: u8,
    pub z: u8,
    pub v: u8,
    pub c: u8,
    pub imask: u8,
    pub s: u8,
    pub irq: u8,
    pub cycles: i64,
    pub cycle_end: i64,
    pub pending: i64,
    pub refresh_deadline: i64,
    pub insn_pc: u32,
    pub jump_from: u32,
    pub jump_kind: u8,
}

pub const SIZE: usize = size_of::<Cpu>();

/// C that does not compile when `struct cpu` is not what [`Cpu`] is.
pub fn layout_check() -> String {
    let mut text = format!("_Static_assert(sizeof(struct cpu) == {SIZE}, \"struct cpu\");\n");
    macro_rules! check {
        ($($field:ident)*) => {$(
            let _ = writeln!(
                text,
                "_Static_assert(__builtin_offsetof(struct cpu, {0}) == {1}, \"cpu.{0}\");",
                stringify!($field),
                offset_of!(Cpu, $field)
            );
        )*};
    }
    check!(d a pc usp x n z v c imask s irq cycles cycle_end pending refresh_deadline insn_pc jump_from jump_kind);
    text
}

#[derive(Clone, Copy, PartialEq)]
pub enum Class {
    Register,
    Flag,
    Other,
}

pub struct Difference {
    pub class: Class,
    pub field: String,
    pub original: u64,
    pub rewrite: u64,
}

impl Cpu {
    /// Takes every field from `bytes`, in the order they have in memory.
    pub fn from_bytes(bytes: &[u8; SIZE]) -> Cpu {
        let word = |at: usize| {
            let bytes = &bytes[at..at + 4];
            u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        };
        let long = |at: usize| (u64::from(word(at + 4)) << 32 | u64::from(word(at))) as i64;
        let flags = offset_of!(Cpu, x);
        Cpu {
            d: std::array::from_fn(|index| word(4 * index)),
            a: std::array::from_fn(|index| word(offset_of!(Cpu, a) + 4 * index)),
            pc: word(offset_of!(Cpu, pc)),
            usp: word(offset_of!(Cpu, usp)),
            x: bytes[flags],
            n: bytes[flags + 1],
            z: bytes[flags + 2],
            v: bytes[flags + 3],
            c: bytes[flags + 4],
            imask: bytes[flags + 5],
            s: bytes[flags + 6],
            irq: bytes[flags + 7],
            cycles: long(offset_of!(Cpu, cycles)),
            cycle_end: long(offset_of!(Cpu, cycle_end)),
            pending: long(offset_of!(Cpu, pending)),
            refresh_deadline: long(offset_of!(Cpu, refresh_deadline)),
            insn_pc: word(offset_of!(Cpu, insn_pc)),
            jump_from: word(offset_of!(Cpu, jump_from)),
            jump_kind: bytes[offset_of!(Cpu, jump_kind)],
        }
    }

    /// With the time charged so far, and without what the original and a rewrite set at different moments.
    pub fn settled(&self) -> Cpu {
        Cpu {
            cycles: self.time(),
            pending: 0,
            insn_pc: 0,
            ..*self
        }
    }

    /// Without time, which only counts and never steers.
    pub fn timeless(&self) -> Cpu {
        Cpu {
            cycles: 0,
            cycle_end: 0,
            pending: 0,
            refresh_deadline: 0,
            insn_pc: 0,
            ..*self
        }
    }

    pub fn time(&self) -> i64 {
        self.cycles.wrapping_add(self.pending)
    }

    pub fn ccr(&self) -> u8 {
        self.x << 4 | self.n << 3 | self.z << 2 | self.v << 1 | self.c
    }

    pub fn set_ccr(&mut self, ccr: u32) {
        let bit = |bit: u32| (ccr >> bit & 1) as u8;
        (self.x, self.n, self.z) = (bit(4), bit(3), bit(2));
        (self.v, self.c) = (bit(1), bit(0));
    }

    pub fn sr(&self) -> u32 {
        u32::from(self.s) << 13 | u32::from(self.imask) << 8 | u32::from(self.ccr())
    }

    fn fields(&self) -> Vec<(Class, String, u64)> {
        let mut fields = Vec::new();
        for (letter, registers) in [("d", self.d), ("a", self.a)] {
            let named = registers.iter().enumerate();
            fields.extend(named.map(|(index, value)| {
                (
                    Class::Register,
                    format!("{letter}{index}"),
                    u64::from(*value),
                )
            }));
        }
        let mut add = |class, name: &str, value| fields.push((class, name.to_string(), value));
        for (name, value) in [
            ("x", self.x),
            ("n", self.n),
            ("z", self.z),
            ("v", self.v),
            ("c", self.c),
        ] {
            add(Class::Flag, name, u64::from(value));
        }
        for (name, value) in [
            ("pc", u64::from(self.pc)),
            ("usp", u64::from(self.usp)),
            ("imask", u64::from(self.imask)),
            ("s", u64::from(self.s)),
            ("irq", u64::from(self.irq)),
            ("cycle_end", self.cycle_end as u64),
            ("pending", self.pending as u64),
            ("refresh_deadline", self.refresh_deadline as u64),
            ("insn_pc", u64::from(self.insn_pc)),
            ("jump_from", u64::from(self.jump_from)),
            ("jump_kind", u64::from(self.jump_kind)),
        ] {
            add(Class::Other, name, value);
        }
        fields
    }

    /// The first field of a class, other than the time, that `rewrite` has different.
    pub fn difference(&self, rewrite: &Cpu, class: Class) -> Option<Difference> {
        let pairs = self.fields().into_iter().zip(rewrite.fields());
        let mut different =
            pairs.filter(|(original, rewrite)| original.0 == class && original.2 != rewrite.2);
        let ((_, field, original), (_, _, rewrite)) = different.next()?;
        Some(Difference {
            class,
            field,
            original,
            rewrite,
        })
    }
}
