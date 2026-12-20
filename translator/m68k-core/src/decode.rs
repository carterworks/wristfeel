//! The 68000 instruction decoder (`tools/m68k/decode.py`).
//!
//! [`decode`] turns the bytes at an address into an [`Insn`] whose fields mirror the Python
//! dataclass field for field, and [`format_insn`] renders it as the Python listing text does.

use crate::python::hex_upper;

macro_rules! named_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $($(#[$variant_meta:meta])* $variant:ident => $text:literal),* $(,)?
        }
    ) => {
        $(#[$meta])*
        pub enum $name {
            $(
                $(#[$variant_meta])*
                #[doc = concat!("Python `'", $text, "'`.")]
                $variant
            ),*
        }

        impl $name {
            /// Every value, in declaration order.
            pub const ALL: &'static [$name] = &[$($name::$variant),*];

            /// Returns the exact string the Python decoder uses for this value.
            pub fn name(self) -> &'static str {
                match self {
                    $($name::$variant => $text),*
                }
            }

            /// Returns the value whose Python string is `text`, or `None` for any other text.
            pub fn from_name(text: &str) -> Option<$name> {
                match text {
                    $($text => Some($name::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

named_enum! {
    /// An effective-address mode (`EA.mode`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum Mode {
        Dreg => "dreg",
        Areg => "areg",
        Ind => "ind",
        Postinc => "postinc",
        Predec => "predec",
        Disp => "disp",
        Index => "index",
        Absw => "absw",
        Absl => "absl",
        Pcdisp => "pcdisp",
        Pcindex => "pcindex",
        Imm => "imm",
    }
}

named_enum! {
    /// How control leaves an instruction (`Insn.flow`).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum Flow {
        #[default]
        Next => "next",
        Call => "call",
        Callind => "callind",
        Jump => "jump",
        Jumpind => "jumpind",
        Cond => "cond",
        Ret => "ret",
        Rte => "rte",
        Trap => "trap",
        Stop => "stop",
        Illegal => "illegal",
    }
}

named_enum! {
    /// An operation (`Insn.op`): one value per string the Python decoder produces.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum Op {
        Illegal => "illegal",
        OriCcr => "ori_ccr",
        OriSr => "ori_sr",
        Ori => "ori",
        AndiCcr => "andi_ccr",
        AndiSr => "andi_sr",
        Andi => "andi",
        Subi => "subi",
        Addi => "addi",
        EoriCcr => "eori_ccr",
        EoriSr => "eori_sr",
        Eori => "eori",
        Cmpi => "cmpi",
        Btst => "btst",
        Bchg => "bchg",
        Bclr => "bclr",
        Bset => "bset",
        Movep => "movep",
        Move => "move",
        Movea => "movea",
        Chk => "chk",
        Lea => "lea",
        MoveFromSr => "move_from_sr",
        MoveToCcr => "move_to_ccr",
        MoveToSr => "move_to_sr",
        Negx => "negx",
        Clr => "clr",
        Neg => "neg",
        Not => "not",
        Nbcd => "nbcd",
        Swap => "swap",
        Pea => "pea",
        Ext => "ext",
        Movem => "movem",
        Tst => "tst",
        Tas => "tas",
        Jsr => "jsr",
        Jmp => "jmp",
        Trap => "trap",
        Link => "link",
        Unlk => "unlk",
        MoveUsp => "move_usp",
        Reset => "reset",
        Nop => "nop",
        Stop => "stop",
        Rte => "rte",
        Rts => "rts",
        Trapv => "trapv",
        Rtr => "rtr",
        Dbcc => "dbcc",
        Scc => "scc",
        Addq => "addq",
        Subq => "subq",
        Bra => "bra",
        Bsr => "bsr",
        Bcc => "bcc",
        Moveq => "moveq",
        Or => "or",
        Divu => "divu",
        Divs => "divs",
        Sbcd => "sbcd",
        Sub => "sub",
        Suba => "suba",
        Subx => "subx",
        Cmp => "cmp",
        Cmpa => "cmpa",
        Cmpm => "cmpm",
        Eor => "eor",
        And => "and",
        Mulu => "mulu",
        Muls => "muls",
        Abcd => "abcd",
        Exg => "exg",
        Add => "add",
        Adda => "adda",
        Addx => "addx",
        Asr => "asr",
        Asl => "asl",
        Lsr => "lsr",
        Lsl => "lsl",
        Roxr => "roxr",
        Roxl => "roxl",
        Ror => "ror",
        Rol => "rol",
    }
}

/// An effective address, field for field the Python `EA` dataclass.
///
/// Fields a mode does not use stay at their defaults (0 or false).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EA {
    /// The addressing mode.
    pub mode: Mode,
    /// The register number 0-7 for the register modes.
    pub reg: u8,
    /// The signed displacement of `disp`, `index`, `pcdisp` and `pcindex`.
    pub disp: i32,
    /// The index register number 0-7 of `index` and `pcindex`.
    pub xreg: u8,
    /// True when the index register is an address register.
    pub xareg: bool,
    /// True when the index register is used as a long, false for a sign-extended word.
    pub xlong: bool,
    /// The immediate, the absolute address (an `absw` is sign-extended to 32 bits), or the
    /// 32-bit target of a PC-relative mode.
    pub value: u32,
}

impl EA {
    /// Creates an operand of `mode` with every other field at its default, like `EA(mode)`.
    pub fn new(mode: Mode) -> EA {
        EA {
            mode,
            reg: 0,
            disp: 0,
            xreg: 0,
            xareg: false,
            xlong: false,
            value: 0,
        }
    }

    /// Creates a register operand, like `EA(mode, reg=reg)`.
    pub fn with_reg(mode: Mode, reg: u8) -> EA {
        EA {
            reg,
            ..EA::new(mode)
        }
    }

    /// Creates an immediate operand, like `EA('imm', value=value)`.
    pub fn imm(value: u32) -> EA {
        EA {
            value,
            ..EA::new(Mode::Imm)
        }
    }
}

/// The Python `Insn.extra` dict: one field per key the decoder ever sets, `None` when absent.
///
/// Only `movem` sets two keys, `to_mem` then `regs`, which is also the field order here, so
/// [`Extra::items`] keeps the dict's insertion order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Extra {
    /// `movem` and `movep`: true when the instruction writes memory.
    pub to_mem: Option<bool>,
    /// `movem`: register numbers (0-7 data, 8-15 address) in the order the Python lists them;
    /// reversed bit order (`15 - bit`) for the predecrement form.
    pub regs: Option<Vec<u8>>,
    /// `trap`: the vector number 0-15.
    pub vector: Option<u8>,
    /// `link`: the signed frame displacement.
    pub disp: Option<i32>,
    /// `move_usp`: true when the instruction writes USP.
    pub to_usp: Option<bool>,
}

/// One value of the `extra` dict, as [`Extra::items`] yields it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraValue<'a> {
    /// A Python `bool`.
    Bool(bool),
    /// A Python `int`.
    Int(i64),
    /// A Python `list` of register numbers.
    Regs(&'a [u8]),
}

impl Extra {
    /// Returns true when no key is set, like an empty Python dict.
    pub fn is_empty(&self) -> bool {
        self.to_mem.is_none()
            && self.regs.is_none()
            && self.vector.is_none()
            && self.disp.is_none()
            && self.to_usp.is_none()
    }

    /// Returns the set keys and their values in the Python dict's insertion order.
    pub fn items(&self) -> Vec<(&'static str, ExtraValue<'_>)> {
        let mut items = Vec::with_capacity(2);
        if let Some(to_mem) = self.to_mem {
            items.push(("to_mem", ExtraValue::Bool(to_mem)));
        }
        if let Some(regs) = &self.regs {
            items.push(("regs", ExtraValue::Regs(regs)));
        }
        if let Some(vector) = self.vector {
            items.push(("vector", ExtraValue::Int(i64::from(vector))));
        }
        if let Some(disp) = self.disp {
            items.push(("disp", ExtraValue::Int(i64::from(disp))));
        }
        if let Some(to_usp) = self.to_usp {
            items.push(("to_usp", ExtraValue::Bool(to_usp)));
        }
        items
    }

    /// Returns Python's `repr()` of the dict, for example `{'to_mem': True, 'regs': [0, 8]}`.
    pub fn repr(&self) -> String {
        let entries: Vec<String> = self
            .items()
            .into_iter()
            .map(|(key, value)| {
                let text = match value {
                    ExtraValue::Bool(true) => "True".to_string(),
                    ExtraValue::Bool(false) => "False".to_string(),
                    ExtraValue::Int(number) => number.to_string(),
                    ExtraValue::Regs(regs) => {
                        let numbers: Vec<String> = regs.iter().map(u8::to_string).collect();
                        format!("[{}]", numbers.join(", "))
                    }
                };
                format!("'{key}': {text}")
            })
            .collect();
        format!("{{{}}}", entries.join(", "))
    }
}

/// A decoded instruction, field for field the Python `Insn` dataclass.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Insn {
    /// The address it was decoded at, exactly as passed to [`decode`] (it may be negative).
    pub addr: i64,
    /// Its length in bytes: 2 plus 2 per extension word.
    pub length: u32,
    /// The operation.
    pub op: Op,
    /// The operand size in bytes (1, 2 or 4), or 0 when the instruction has none.
    pub size: u8,
    /// The source operand, if any.
    pub src: Option<EA>,
    /// The destination operand, if any.
    pub dst: Option<EA>,
    /// The condition code 0-15 of `bcc`, `dbcc` and `scc` (an index into [`CC_NAMES`]).
    pub cond: Option<u8>,
    /// The branch, call or jump target. It is 32 bits wide, not masked to 24: a backward
    /// branch at address 0 gives `0xFFFFFFFE` and `jmp $9000.w` gives `0xFFFF9000`.
    pub target: Option<i64>,
    /// How control leaves the instruction.
    pub flow: Flow,
    /// Operation-specific values (the Python `extra` dict).
    pub extra: Extra,
    /// The opcode word followed by the extension words; empty when even the opcode word could
    /// not be read.
    pub words: Vec<u16>,
}

impl Insn {
    /// Creates an instruction with the Python dataclass defaults: size 0, no operands,
    /// condition or target, flow `next`, empty `extra` and no words.
    pub fn new(addr: i64, length: u32, op: Op) -> Insn {
        Insn {
            addr,
            length,
            op,
            size: 0,
            src: None,
            dst: None,
            cond: None,
            target: None,
            flow: Flow::Next,
            extra: Extra::default(),
            words: Vec::new(),
        }
    }

    fn illegal(addr: i64, words: Vec<u16>) -> Insn {
        Insn {
            flow: Flow::Illegal,
            words,
            ..Insn::new(addr, 2, Op::Illegal)
        }
    }
}

/// The condition-code mnemonics indexed by [`Insn::cond`] (`CC_NAMES`).
pub const CC_NAMES: [&str; 16] = [
    "t", "f", "hi", "ls", "cc", "cs", "ne", "eq", "vc", "vs", "pl", "mi", "ge", "lt", "gt", "le",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ModeSet(u16);

impl ModeSet {
    const fn of(modes: &[Mode]) -> ModeSet {
        let mut bits = 0;
        let mut index = 0;
        while index < modes.len() {
            bits |= 1 << modes[index] as u16;
            index += 1;
        }
        ModeSet(bits)
    }

    const fn with(self, modes: &[Mode]) -> ModeSet {
        ModeSet(self.0 | ModeSet::of(modes).0)
    }

    const fn without(self, modes: &[Mode]) -> ModeSet {
        ModeSet(self.0 & !ModeSet::of(modes).0)
    }

    fn contains(self, mode: Mode) -> bool {
        self.0 & (1 << mode as u16) != 0
    }
}

const DATA_ALTERABLE: ModeSet = ModeSet::of(&[
    Mode::Dreg,
    Mode::Ind,
    Mode::Postinc,
    Mode::Predec,
    Mode::Disp,
    Mode::Index,
    Mode::Absw,
    Mode::Absl,
]);
const MEMORY_ALTERABLE: ModeSet = DATA_ALTERABLE.without(&[Mode::Dreg]);
const CONTROL: ModeSet = ModeSet::of(&[
    Mode::Ind,
    Mode::Disp,
    Mode::Index,
    Mode::Absw,
    Mode::Absl,
    Mode::Pcdisp,
    Mode::Pcindex,
]);
const ALL: ModeSet = DATA_ALTERABLE.with(&[Mode::Areg, Mode::Pcdisp, Mode::Pcindex, Mode::Imm]);
const ALL_BUT_AREG: ModeSet = ALL.without(&[Mode::Areg]);
const MOVEM_TO_MEMORY: ModeSet = ModeSet::of(&[
    Mode::Ind,
    Mode::Predec,
    Mode::Disp,
    Mode::Index,
    Mode::Absw,
    Mode::Absl,
]);
const MOVEM_FROM_MEMORY: ModeSet = CONTROL.with(&[Mode::Postinc]);

const SIZE_BY_FIELD: [u8; 3] = [1, 2, 4];

const SHIFT_OPS: [[Op; 2]; 4] = [
    [Op::Asr, Op::Asl],
    [Op::Lsr, Op::Lsl],
    [Op::Roxr, Op::Roxl],
    [Op::Ror, Op::Rol],
];

/// Python's `_Bad` and `_Short`: both end the decode as an `illegal` instruction, so the
/// distinction only documents why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecodeError {
    Bad,
    Short,
}

type Decoded = Result<Insn, DecodeError>;

fn signed(value: u32, bits: u32) -> i32 {
    let sign = 1u32 << (bits - 1);
    if value & sign != 0 {
        (value & (sign - 1)) as i32 - sign as i32
    } else {
        value as i32
    }
}

fn mode_name(mode: u16, reg: u16) -> Option<Mode> {
    if mode == 7 {
        return [
            Some(Mode::Absw),
            Some(Mode::Absl),
            Some(Mode::Pcdisp),
            Some(Mode::Pcindex),
            Some(Mode::Imm),
            None,
            None,
            None,
        ][usize::from(reg)];
    }
    Some(
        [
            Mode::Dreg,
            Mode::Areg,
            Mode::Ind,
            Mode::Postinc,
            Mode::Predec,
            Mode::Disp,
            Mode::Index,
        ][usize::from(mode)],
    )
}

fn allowed(mode: u16, reg: u16, allowed: ModeSet) -> bool {
    mode_name(mode, reg).is_some_and(|name| allowed.contains(name))
}

fn shift_op(shift_type: u16, left: bool) -> Op {
    SHIFT_OPS[usize::from(shift_type & 3)][usize::from(left)]
}

fn movem_registers(register_mask: u16, predec: bool) -> Vec<u8> {
    (0..16u8)
        .filter(|bit| register_mask & (1 << bit) != 0)
        .map(|bit| if predec { 15 - bit } else { bit })
        .collect()
}

// No 68000 instruction has more than four extension words (move.l #imm,(abs).l), so they fit
// in a fixed buffer and the decode allocates only the final `words` vector.
const MAX_EXTENSION_WORDS: usize = 4;

struct Decoder<'a> {
    rom: &'a [u8],
    addr: i64,
    word: u16,
    pos: i64,
    extensions: [u16; MAX_EXTENSION_WORDS],
    extension_count: usize,
}

impl Decoder<'_> {
    fn read_word(&mut self) -> Result<u16, DecodeError> {
        let pos = self.pos;
        if pos < 0 || pos > self.rom.len() as i64 - 2 {
            return Err(DecodeError::Short);
        }
        let start = pos as usize;
        let value = u16::from_be_bytes([self.rom[start], self.rom[start + 1]]);
        self.extensions[self.extension_count] = value;
        self.extension_count += 1;
        self.pos = pos + 2;
        Ok(value)
    }

    fn read_long(&mut self) -> Result<u32, DecodeError> {
        let high = u32::from(self.read_word()?);
        let low = u32::from(self.read_word()?);
        Ok((high << 16) | low)
    }

    fn read_immediate(&mut self, size: u8) -> Result<u32, DecodeError> {
        match size {
            1 => Ok(u32::from(self.read_word()?) & 0xFF),
            2 => Ok(u32::from(self.read_word()?)),
            4 => self.read_long(),
            _ => Err(DecodeError::Bad),
        }
    }

    fn read_index(&mut self, ea: EA) -> Result<EA, DecodeError> {
        let extension = self.read_word()?;
        Ok(EA {
            disp: signed(u32::from(extension) & 0xFF, 8),
            xreg: ((extension >> 12) & 7) as u8,
            xareg: extension & 0x8000 != 0,
            xlong: extension & 0x0800 != 0,
            ..ea
        })
    }

    fn read_ea(&mut self, mode: u16, reg: u16, size: u8) -> Result<EA, DecodeError> {
        let name = mode_name(mode, reg).ok_or(DecodeError::Bad)?;
        let reg = reg as u8;
        match name {
            Mode::Dreg | Mode::Areg | Mode::Ind | Mode::Postinc | Mode::Predec => {
                Ok(EA::with_reg(name, reg))
            }
            Mode::Disp => Ok(EA {
                disp: signed(u32::from(self.read_word()?), 16),
                ..EA::with_reg(Mode::Disp, reg)
            }),
            Mode::Index => self.read_index(EA::with_reg(Mode::Index, reg)),
            Mode::Absw => Ok(EA {
                value: signed(u32::from(self.read_word()?), 16) as u32,
                ..EA::new(Mode::Absw)
            }),
            Mode::Absl => Ok(EA {
                value: self.read_long()?,
                ..EA::new(Mode::Absl)
            }),
            Mode::Pcdisp => {
                let extension_addr = self.pos;
                let displacement = signed(u32::from(self.read_word()?), 16);
                Ok(EA {
                    disp: displacement,
                    value: (extension_addr + i64::from(displacement)) as u32,
                    ..EA::new(Mode::Pcdisp)
                })
            }
            Mode::Pcindex => {
                let extension_addr = self.pos;
                let ea = self.read_index(EA::new(Mode::Pcindex))?;
                Ok(EA {
                    value: (extension_addr + i64::from(ea.disp)) as u32,
                    ..ea
                })
            }
            Mode::Imm => Ok(EA::imm(self.read_immediate(size)?)),
        }
    }

    fn insn(&self, op: Op) -> Insn {
        let extensions = &self.extensions[..self.extension_count];
        let mut words = Vec::with_capacity(1 + extensions.len());
        words.push(self.word);
        words.extend_from_slice(extensions);
        Insn {
            words,
            ..Insn::new(self.addr, 2 + 2 * extensions.len() as u32, op)
        }
    }

    fn sized(&self, op: Op, size: u8, src: Option<EA>, dst: Option<EA>) -> Insn {
        Insn {
            size,
            src,
            dst,
            ..self.insn(op)
        }
    }

    fn mode(&self) -> u16 {
        (self.word >> 3) & 7
    }

    fn reg(&self) -> u16 {
        self.word & 7
    }

    fn high_reg(&self) -> u8 {
        ((self.word >> 9) & 7) as u8
    }

    fn checked_ea(&mut self, set: ModeSet, size: u8) -> Result<EA, DecodeError> {
        let (mode, reg) = (self.mode(), self.reg());
        if !allowed(mode, reg, set) {
            return Err(DecodeError::Bad);
        }
        self.read_ea(mode, reg, size)
    }

    fn ea_operand(&mut self, op: Op, size: u8, set: ModeSet) -> Decoded {
        let operand = self.checked_ea(set, size)?;
        Ok(self.sized(op, size, None, Some(operand)))
    }

    fn ea_source(&mut self, op: Op, size: u8, set: ModeSet) -> Decoded {
        let operand = self.checked_ea(set, size)?;
        Ok(self.sized(op, size, Some(operand), None))
    }

    fn immediate_ea(&mut self, op: Op) -> Decoded {
        let field = (self.word >> 6) & 3;
        if field == 3 {
            return Err(DecodeError::Bad);
        }
        let size = SIZE_BY_FIELD[usize::from(field)];
        let (mode, reg) = (self.mode(), self.reg());
        if !allowed(mode, reg, DATA_ALTERABLE) {
            return Err(DecodeError::Bad);
        }
        let value = self.read_immediate(size)?;
        let destination = self.read_ea(mode, reg, size)?;
        Ok(self.sized(op, size, Some(EA::imm(value)), Some(destination)))
    }

    fn immediate_special(&mut self, op: Op, size: u8) -> Decoded {
        let value = self.read_immediate(size)?;
        Ok(self.sized(op, size, Some(EA::imm(value)), None))
    }

    fn bit_op(&self) -> Op {
        [Op::Btst, Op::Bchg, Op::Bclr, Op::Bset][usize::from((self.word >> 6) & 3)]
    }

    fn bit_size(&self) -> u8 {
        if self.mode() == 0 { 4 } else { 1 }
    }

    fn dynamic_bit(&mut self) -> Decoded {
        let op = self.bit_op();
        let set = if op == Op::Btst {
            ALL_BUT_AREG
        } else {
            DATA_ALTERABLE
        };
        let size = self.bit_size();
        let destination = self.checked_ea(set, size)?;
        let source = EA::with_reg(Mode::Dreg, self.high_reg());
        Ok(self.sized(op, size, Some(source), Some(destination)))
    }

    fn static_bit(&mut self) -> Decoded {
        let op = self.bit_op();
        let bit_number = self.read_word()?;
        let set = if op == Op::Btst {
            DATA_ALTERABLE.with(&[Mode::Pcdisp, Mode::Pcindex])
        } else {
            DATA_ALTERABLE
        };
        let size = self.bit_size();
        let destination = self.checked_ea(set, size)?;
        let source = EA::imm(u32::from(bit_number));
        Ok(self.sized(op, size, Some(source), Some(destination)))
    }

    fn movep(&mut self) -> Decoded {
        let mode = (self.word >> 6) & 3;
        let to_memory = mode >= 2;
        let size = if mode & 1 == 0 { 2 } else { 4 };
        let displacement = signed(u32::from(self.read_word()?), 16);
        let memory = EA {
            disp: displacement,
            ..EA::with_reg(Mode::Disp, self.reg() as u8)
        };
        let data = EA::with_reg(Mode::Dreg, self.high_reg());
        let (source, destination) = if to_memory {
            (data, memory)
        } else {
            (memory, data)
        };
        Ok(Insn {
            extra: Extra {
                to_mem: Some(to_memory),
                ..Extra::default()
            },
            ..self.sized(Op::Movep, size, Some(source), Some(destination))
        })
    }

    fn line0(&mut self) -> Decoded {
        let word = self.word;
        if word & 0x0100 != 0 {
            if word & 0x0038 == 0x0008 {
                return self.movep();
            }
            return self.dynamic_bit();
        }
        match word & 0x0F00 {
            0x0000 => match word {
                0x003C => self.immediate_special(Op::OriCcr, 1),
                0x007C => self.immediate_special(Op::OriSr, 2),
                _ => self.immediate_ea(Op::Ori),
            },
            0x0200 => match word {
                0x023C => self.immediate_special(Op::AndiCcr, 1),
                0x027C => self.immediate_special(Op::AndiSr, 2),
                _ => self.immediate_ea(Op::Andi),
            },
            0x0400 => self.immediate_ea(Op::Subi),
            0x0600 => self.immediate_ea(Op::Addi),
            0x0800 => self.static_bit(),
            0x0A00 => match word {
                0x0A3C => self.immediate_special(Op::EoriCcr, 1),
                0x0A7C => self.immediate_special(Op::EoriSr, 2),
                _ => self.immediate_ea(Op::Eori),
            },
            0x0C00 => self.immediate_ea(Op::Cmpi),
            _ => Err(DecodeError::Bad),
        }
    }

    fn line_move(&mut self) -> Decoded {
        let size = match self.word >> 12 {
            1 => 1,
            2 => 4,
            _ => 2,
        };
        let (source_mode, source_reg) = (self.mode(), self.reg());
        let destination_mode = (self.word >> 6) & 7;
        let destination_reg = (self.word >> 9) & 7;
        let source_allowed = if size == 1 { ALL_BUT_AREG } else { ALL };
        let destination_allowed = if size == 1 {
            DATA_ALTERABLE
        } else {
            DATA_ALTERABLE.with(&[Mode::Areg])
        };
        if !allowed(source_mode, source_reg, source_allowed)
            || !allowed(destination_mode, destination_reg, destination_allowed)
        {
            return Err(DecodeError::Bad);
        }
        let source = self.read_ea(source_mode, source_reg, size)?;
        let destination = self.read_ea(destination_mode, destination_reg, size)?;
        let op = if destination_mode == 1 {
            Op::Movea
        } else {
            Op::Move
        };
        Ok(self.sized(op, size, Some(source), Some(destination)))
    }

    fn alu_er(&mut self, op: Op, size: u8, set: ModeSet) -> Decoded {
        let source = self.checked_ea(set, size)?;
        let destination = EA::with_reg(Mode::Dreg, self.high_reg());
        Ok(self.sized(op, size, Some(source), Some(destination)))
    }

    fn alu_re(&mut self, op: Op, size: u8) -> Decoded {
        let source = EA::with_reg(Mode::Dreg, self.high_reg());
        let destination = self.checked_ea(MEMORY_ALTERABLE, size)?;
        Ok(self.sized(op, size, Some(source), Some(destination)))
    }

    fn register_pair(&self, op: Op, size: u8, predec: bool) -> Insn {
        let mode = if predec { Mode::Predec } else { Mode::Dreg };
        let source = EA::with_reg(mode, self.reg() as u8);
        let destination = EA::with_reg(mode, self.high_reg());
        self.sized(op, size, Some(source), Some(destination))
    }

    fn line4(&mut self) -> Decoded {
        let n = (self.word >> 9) & 7;
        let g = (self.word >> 6) & 7;
        if g == 6 {
            let source = self.checked_ea(ALL_BUT_AREG, 2)?;
            let destination = EA::with_reg(Mode::Dreg, n as u8);
            return Ok(self.sized(Op::Chk, 2, Some(source), Some(destination)));
        }
        if g == 7 {
            let source = self.checked_ea(CONTROL, 4)?;
            let destination = EA::with_reg(Mode::Areg, n as u8);
            return Ok(self.sized(Op::Lea, 4, Some(source), Some(destination)));
        }
        match n {
            0..=3 => self.line4_unary(n, g),
            4 => self.line4_group4(g),
            5 => self.line4_tst(g),
            6 if g == 2 || g == 3 => self.movem(if g == 2 { 2 } else { 4 }, false),
            7 => match g {
                1 => self.line4_misc(),
                2 => self.jump(Op::Jsr, Flow::Call, Flow::Callind),
                3 => self.jump(Op::Jmp, Flow::Jump, Flow::Jumpind),
                _ => Err(DecodeError::Bad),
            },
            _ => Err(DecodeError::Bad),
        }
    }

    fn line4_unary(&mut self, n: u16, g: u16) -> Decoded {
        if g == 3 {
            return match n {
                0 => self.ea_operand(Op::MoveFromSr, 2, DATA_ALTERABLE),
                2 => self.ea_source(Op::MoveToCcr, 2, ALL_BUT_AREG),
                3 => self.ea_source(Op::MoveToSr, 2, ALL_BUT_AREG),
                _ => Err(DecodeError::Bad),
            };
        }
        if g > 2 {
            return Err(DecodeError::Bad);
        }
        let op = [Op::Negx, Op::Clr, Op::Neg, Op::Not][usize::from(n)];
        self.ea_operand(op, SIZE_BY_FIELD[usize::from(g)], DATA_ALTERABLE)
    }

    fn line4_group4(&mut self, g: u16) -> Decoded {
        let mode = self.mode();
        let register = EA::with_reg(Mode::Dreg, self.reg() as u8);
        match g {
            0 => self.ea_operand(Op::Nbcd, 1, DATA_ALTERABLE),
            1 if mode == 0 => Ok(Insn {
                dst: Some(register),
                ..self.insn(Op::Swap)
            }),
            1 => {
                let source = self.checked_ea(CONTROL, 4)?;
                Ok(self.sized(Op::Pea, 4, Some(source), None))
            }
            2 | 3 => {
                let size = if g == 2 { 2 } else { 4 };
                if mode == 0 {
                    return Ok(self.sized(Op::Ext, size, None, Some(register)));
                }
                self.movem(size, true)
            }
            _ => Err(DecodeError::Bad),
        }
    }

    fn line4_tst(&mut self, g: u16) -> Decoded {
        match g {
            0..=2 => self.ea_operand(Op::Tst, SIZE_BY_FIELD[usize::from(g)], DATA_ALTERABLE),
            3 if self.word == 0x4AFC => Err(DecodeError::Bad),
            3 => self.ea_operand(Op::Tas, 1, DATA_ALTERABLE),
            _ => Err(DecodeError::Bad),
        }
    }

    fn jump(&mut self, op: Op, direct: Flow, indirect: Flow) -> Decoded {
        let source = self.checked_ea(CONTROL, 4)?;
        let insn = self.sized(op, 0, Some(source), None);
        if matches!(source.mode, Mode::Absw | Mode::Absl | Mode::Pcdisp) {
            return Ok(Insn {
                target: Some(i64::from(source.value)),
                flow: direct,
                ..insn
            });
        }
        Ok(Insn {
            flow: indirect,
            ..insn
        })
    }

    fn line4_misc(&mut self) -> Decoded {
        let word = self.word;
        let low = word & 0xFF;
        let low_areg = EA::with_reg(Mode::Areg, (low & 7) as u8);
        match low {
            0x40..=0x4F => Ok(Insn {
                extra: Extra {
                    vector: Some((low & 0xF) as u8),
                    ..Extra::default()
                },
                flow: Flow::Trap,
                ..self.insn(Op::Trap)
            }),
            0x50..=0x57 => {
                let displacement = signed(u32::from(self.read_word()?), 16);
                Ok(Insn {
                    src: Some(low_areg),
                    extra: Extra {
                        disp: Some(displacement),
                        ..Extra::default()
                    },
                    ..self.insn(Op::Link)
                })
            }
            0x58..=0x5F => Ok(Insn {
                src: Some(low_areg),
                ..self.insn(Op::Unlk)
            }),
            0x60..=0x67 => Ok(Insn {
                src: Some(low_areg),
                extra: Extra {
                    to_usp: Some(true),
                    ..Extra::default()
                },
                ..self.insn(Op::MoveUsp)
            }),
            0x68..=0x6F => Ok(Insn {
                dst: Some(low_areg),
                extra: Extra {
                    to_usp: Some(false),
                    ..Extra::default()
                },
                ..self.insn(Op::MoveUsp)
            }),
            0x70 => Ok(self.insn(Op::Reset)),
            0x71 => Ok(self.insn(Op::Nop)),
            0x72 => {
                let value = u32::from(self.read_word()?);
                Ok(Insn {
                    flow: Flow::Stop,
                    ..self.sized(Op::Stop, 2, Some(EA::imm(value)), None)
                })
            }
            0x73 => Ok(Insn {
                flow: Flow::Rte,
                ..self.insn(Op::Rte)
            }),
            0x75 => Ok(Insn {
                flow: Flow::Ret,
                ..self.insn(Op::Rts)
            }),
            0x76 => Ok(self.insn(Op::Trapv)),
            0x77 => Ok(Insn {
                flow: Flow::Ret,
                ..self.insn(Op::Rtr)
            }),
            _ => Err(DecodeError::Bad),
        }
    }

    fn movem(&mut self, size: u8, to_memory: bool) -> Decoded {
        let (mode, reg) = (self.mode(), self.reg());
        let set = if to_memory {
            MOVEM_TO_MEMORY
        } else {
            MOVEM_FROM_MEMORY
        };
        if !allowed(mode, reg, set) {
            return Err(DecodeError::Bad);
        }
        let register_mask = self.read_word()?;
        let memory = self.read_ea(mode, reg, size)?;
        let predec = to_memory && memory.mode == Mode::Predec;
        let extra = Extra {
            to_mem: Some(to_memory),
            regs: Some(movem_registers(register_mask, predec)),
            ..Extra::default()
        };
        let (source, destination) = if to_memory {
            (None, Some(memory))
        } else {
            (Some(memory), None)
        };
        Ok(Insn {
            extra,
            ..self.sized(Op::Movem, size, source, destination)
        })
    }

    fn branch_target(&self, displacement: i32) -> i64 {
        (self.addr + 2 + i64::from(displacement)) & 0xFFFF_FFFF
    }

    fn quick_count(&self) -> u32 {
        match self.high_reg() {
            0 => 8,
            count => u32::from(count),
        }
    }

    fn line5(&mut self) -> Decoded {
        let word = self.word;
        if word & 0x00C0 == 0x00C0 {
            let condition = ((word >> 8) & 0xF) as u8;
            if word & 0x00F8 == 0x00C8 {
                let displacement = signed(u32::from(self.read_word()?), 16);
                return Ok(Insn {
                    cond: Some(condition),
                    dst: Some(EA::with_reg(Mode::Dreg, self.reg() as u8)),
                    target: Some(self.branch_target(displacement)),
                    flow: Flow::Cond,
                    ..self.insn(Op::Dbcc)
                });
            }
            let insn = self.ea_operand(Op::Scc, 1, DATA_ALTERABLE)?;
            return Ok(Insn {
                cond: Some(condition),
                ..insn
            });
        }
        let op = if word & 0x0100 != 0 {
            Op::Subq
        } else {
            Op::Addq
        };
        let size = SIZE_BY_FIELD[usize::from((word >> 6) & 3)];
        let set = if size == 1 {
            DATA_ALTERABLE
        } else {
            DATA_ALTERABLE.with(&[Mode::Areg])
        };
        let destination = self.checked_ea(set, size)?;
        Ok(self.sized(
            op,
            size,
            Some(EA::imm(self.quick_count())),
            Some(destination),
        ))
    }

    fn line6(&mut self) -> Decoded {
        let word = self.word;
        // Musashi gives the 68020 Bcc.L encoding priority, so it marks every
        // 0x6?FF word as a 68020-only instruction and thus invalid on a 68000.
        if word & 0x00FF == 0x00FF {
            return Err(DecodeError::Bad);
        }
        let condition = ((word >> 8) & 0xF) as u8;
        let displacement = if word & 0x00FF == 0 {
            signed(u32::from(self.read_word()?), 16)
        } else {
            signed(u32::from(word) & 0xFF, 8)
        };
        let target = Some(self.branch_target(displacement));
        Ok(match condition {
            0 => Insn {
                target,
                flow: Flow::Jump,
                ..self.insn(Op::Bra)
            },
            1 => Insn {
                target,
                flow: Flow::Call,
                ..self.insn(Op::Bsr)
            },
            _ => Insn {
                cond: Some(condition),
                target,
                flow: Flow::Cond,
                ..self.insn(Op::Bcc)
            },
        })
    }

    fn line7(&mut self) -> Decoded {
        let word = self.word;
        if word & 0x0100 != 0 {
            return Err(DecodeError::Bad);
        }
        let immediate = u32::from(word) & 0xFF;
        let value = if immediate & 0x80 != 0 {
            immediate | 0xFFFF_FF00
        } else {
            immediate
        };
        let destination = EA::with_reg(Mode::Dreg, self.high_reg());
        Ok(self.sized(Op::Moveq, 4, Some(EA::imm(value)), Some(destination)))
    }

    fn register_destination(&mut self, op: Op, set: ModeSet, size: u8, mode: Mode) -> Decoded {
        let source = self.checked_ea(set, size)?;
        let destination = EA::with_reg(mode, self.high_reg());
        Ok(self.sized(op, size, Some(source), Some(destination)))
    }

    fn line8(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        match g {
            0..=2 => self.alu_er(Op::Or, SIZE_BY_FIELD[usize::from(g)], ALL_BUT_AREG),
            3 => self.register_destination(Op::Divu, ALL_BUT_AREG, 2, Mode::Dreg),
            7 => self.register_destination(Op::Divs, ALL_BUT_AREG, 2, Mode::Dreg),
            4 if mode <= 1 => Ok(self.register_pair(Op::Sbcd, 1, mode == 1)),
            // PACK shadows OR.W Dn,Dm and UNPK shadows OR.L Dn,Dm; neither exists on the 68000.
            5 | 6 if mode == 0 => Err(DecodeError::Bad),
            _ => self.alu_re(Op::Or, SIZE_BY_FIELD[usize::from(g - 4)]),
        }
    }

    fn arithmetic_line(&mut self, op: Op, address_op: Op, extend_op: Op) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        match g {
            0..=2 => {
                let size = SIZE_BY_FIELD[usize::from(g)];
                self.alu_er(op, size, if size == 1 { ALL_BUT_AREG } else { ALL })
            }
            3 => self.register_destination(address_op, ALL, 2, Mode::Areg),
            7 => self.register_destination(address_op, ALL, 4, Mode::Areg),
            _ => {
                let size = SIZE_BY_FIELD[usize::from(g - 4)];
                if mode <= 1 {
                    return Ok(self.register_pair(extend_op, size, mode == 1));
                }
                self.alu_re(op, size)
            }
        }
    }

    fn line_b(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        match g {
            0..=2 => {
                let size = SIZE_BY_FIELD[usize::from(g)];
                self.alu_er(Op::Cmp, size, if size == 1 { ALL_BUT_AREG } else { ALL })
            }
            3 => self.register_destination(Op::Cmpa, ALL, 2, Mode::Areg),
            7 => self.register_destination(Op::Cmpa, ALL, 4, Mode::Areg),
            _ => {
                let size = SIZE_BY_FIELD[usize::from(g - 4)];
                if self.mode() == 1 {
                    return Ok(self.sized(
                        Op::Cmpm,
                        size,
                        Some(EA::with_reg(Mode::Postinc, self.reg() as u8)),
                        Some(EA::with_reg(Mode::Postinc, self.high_reg())),
                    ));
                }
                let destination = self.checked_ea(DATA_ALTERABLE, size)?;
                let source = EA::with_reg(Mode::Dreg, self.high_reg());
                Ok(self.sized(Op::Eor, size, Some(source), Some(destination)))
            }
        }
    }

    fn exchange(&self, source_mode: Mode, destination_mode: Mode) -> Insn {
        Insn {
            src: Some(EA::with_reg(source_mode, self.high_reg())),
            dst: Some(EA::with_reg(destination_mode, self.reg() as u8)),
            ..self.insn(Op::Exg)
        }
    }

    fn line_c(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        match (g, mode) {
            (0..=2, _) => self.alu_er(Op::And, SIZE_BY_FIELD[usize::from(g)], ALL_BUT_AREG),
            (3, _) => self.register_destination(Op::Mulu, ALL_BUT_AREG, 2, Mode::Dreg),
            (7, _) => self.register_destination(Op::Muls, ALL_BUT_AREG, 2, Mode::Dreg),
            (4, 0 | 1) => Ok(self.register_pair(Op::Abcd, 1, mode == 1)),
            (5, 0) => Ok(self.exchange(Mode::Dreg, Mode::Dreg)),
            (5, 1) => Ok(self.exchange(Mode::Areg, Mode::Areg)),
            (6, 1) => Ok(self.exchange(Mode::Dreg, Mode::Areg)),
            _ => self.alu_re(Op::And, SIZE_BY_FIELD[usize::from(g - 4)]),
        }
    }

    fn line_e(&mut self) -> Decoded {
        let word = self.word;
        let left = word & 0x0100 != 0;
        if word & 0x00C0 != 0x00C0 {
            let size = SIZE_BY_FIELD[usize::from((word >> 6) & 3)];
            let op = shift_op((word >> 3) & 3, left);
            let source = if word & 0x0020 != 0 {
                EA::with_reg(Mode::Dreg, self.high_reg())
            } else {
                EA::imm(self.quick_count())
            };
            let destination = EA::with_reg(Mode::Dreg, self.reg() as u8);
            return Ok(self.sized(op, size, Some(source), Some(destination)));
        }
        if word & 0x0800 != 0 {
            return Err(DecodeError::Bad);
        }
        let op = shift_op((word >> 9) & 3, left);
        let destination = self.checked_ea(MEMORY_ALTERABLE, 2)?;
        Ok(self.sized(op, 2, None, Some(destination)))
    }

    fn decode_line(&mut self) -> Decoded {
        match self.word >> 12 {
            0 => self.line0(),
            1..=3 => self.line_move(),
            4 => self.line4(),
            5 => self.line5(),
            6 => self.line6(),
            7 => self.line7(),
            8 => self.line8(),
            9 => self.arithmetic_line(Op::Sub, Op::Suba, Op::Subx),
            0xB => self.line_b(),
            0xC => self.line_c(),
            0xD => self.arithmetic_line(Op::Add, Op::Adda, Op::Addx),
            0xE => self.line_e(),
            _ => Err(DecodeError::Bad),
        }
    }
}

/// Decodes the 68000 instruction at `addr` in `rom` (`decode(rom, addr)`).
///
/// `rom` is any byte buffer: usually [`Image::flat`](crate::Image::flat), so bytes past a
/// segment's end read as zero, but a short buffer works too. No alignment is required.
///
/// Returns the decoded instruction. Decoding never fails: like the Python, which catches every
/// exception, an unknown or 68020-only encoding, or one whose extension words run past the end
/// of `rom`, comes back as op [`Op::Illegal`] with flow [`Flow::Illegal`], length 2 and
/// `words == [opcode]`; when not even the opcode word can be read (`addr` negative or too
/// close to the end), `words` is empty.
///
/// ```
/// use m68k_core::{Flow, Op, decode, format_insn};
///
/// let rom = [0x4E, 0xB9, 0x00, 0x00, 0x12, 0x34, 0x4E, 0x75];
/// let call = decode(&rom, 0);
/// assert_eq!((call.op, call.flow, call.target), (Op::Jsr, Flow::Call, Some(0x1234)));
/// assert_eq!(call.length, 6);
/// assert_eq!(format_insn(&call), "jsr $00001234");
/// assert_eq!(decode(&rom, 6).op, Op::Rts);
/// assert_eq!(decode(&rom, 7).words, Vec::<u16>::new());
/// ```
pub fn decode(rom: &[u8], addr: i64) -> Insn {
    if addr < 0 || addr > rom.len() as i64 - 2 {
        return Insn::illegal(addr, Vec::new());
    }
    let start = addr as usize;
    let word = u16::from_be_bytes([rom[start], rom[start + 1]]);
    let mut decoder = Decoder {
        rom,
        addr,
        word,
        pos: addr + 2,
        extensions: [0; MAX_EXTENSION_WORDS],
        extension_count: 0,
    };
    decoder
        .decode_line()
        .unwrap_or_else(|_| Insn::illegal(addr, vec![word]))
}

fn signed_text(value: i64) -> String {
    if value < 0 {
        format!("-${:X}", value.unsigned_abs())
    } else {
        format!("${value:X}")
    }
}

fn index_text(operand: &EA) -> String {
    format!(
        "{}{}.{}",
        if operand.xareg { 'a' } else { 'd' },
        operand.xreg,
        if operand.xlong { 'l' } else { 'w' }
    )
}

fn ea_text(operand: Option<&EA>) -> String {
    let Some(operand) = operand else {
        return "?".to_string();
    };
    let reg = operand.reg;
    match operand.mode {
        Mode::Dreg => format!("d{reg}"),
        Mode::Areg => format!("a{reg}"),
        Mode::Ind => format!("(a{reg})"),
        Mode::Postinc => format!("(a{reg})+"),
        Mode::Predec => format!("-(a{reg})"),
        Mode::Disp => format!("({},a{reg})", signed_text(i64::from(operand.disp))),
        Mode::Index => format!(
            "({},a{reg},{})",
            signed_text(i64::from(operand.disp)),
            index_text(operand)
        ),
        Mode::Absw => format!("(${:08X}).w", operand.value),
        Mode::Absl => format!("(${:08X}).l", operand.value),
        Mode::Pcdisp => format!("(${:08X},pc)", operand.value),
        Mode::Pcindex => format!("(${:08X},pc,{})", operand.value, index_text(operand)),
        Mode::Imm => format!("#${:X}", operand.value),
    }
}

fn sized_name(name: &str, size: u8) -> String {
    match size {
        1 => format!("{name}.b"),
        2 => format!("{name}.w"),
        4 => format!("{name}.l"),
        _ => name.to_string(),
    }
}

fn register_name(register: u8) -> String {
    if register >= 8 {
        format!("a{}", register - 8)
    } else {
        format!("d{register}")
    }
}

fn register_list(registers: &[u8]) -> String {
    let Some((&first, rest)) = registers.split_first() else {
        return String::new();
    };
    let step = if registers.len() == 1 || registers[1] > registers[0] {
        1
    } else {
        -1
    };
    let mut runs = Vec::new();
    let (mut start, mut previous) = (first, first);
    for &register in rest {
        let same_class = (register >= 8) == (previous >= 8);
        if same_class && i32::from(register) == i32::from(previous) + step {
            previous = register;
            continue;
        }
        runs.push((start, previous));
        (start, previous) = (register, register);
    }
    runs.push((start, previous));
    let names: Vec<String> = runs
        .iter()
        .map(|&(first, last)| {
            if first == last {
                register_name(first)
            } else {
                format!("{}-{}", register_name(first), register_name(last))
            }
        })
        .collect();
    names.join("/")
}

fn cc_name(cond: u8) -> &'static str {
    CC_NAMES.get(usize::from(cond)).copied().unwrap_or("?")
}

fn base_name(name: &str) -> &str {
    name.split_once('_').map_or(name, |(base, _)| base)
}

/// Renders `insn` as the Python `format_insn` listing text, for example `move.w d0, (a1)+`,
/// `bne.s $00001234` or `dc.w $4AFC` for an illegal word.
///
/// Returns the text. A malformed instruction that the decoder never produces (a `bcc` without
/// a condition, or a condition above 15) renders its condition as `?` where Python would raise.
///
/// ```
/// use m68k_core::{decode, format_insn};
///
/// let movem = decode(&[0x48, 0xE7, 0xC0, 0x80], 0);
/// assert_eq!(format_insn(&movem), "movem.l a0/d1-d0, -(a7)");
/// assert_eq!(format_insn(&decode(&[0x4A, 0xFC], 0)), "dc.w $4AFC");
/// ```
pub fn format_insn(insn: &Insn) -> String {
    let op = insn.op;
    let src = insn.src.as_ref();
    let dst = insn.dst.as_ref();
    let name = op.name();
    match op {
        Op::Illegal => match insn.words.first() {
            Some(word) => format!("dc.w ${word:04X}"),
            None => "illegal".to_string(),
        },
        Op::Rts | Op::Rte | Op::Rtr | Op::Nop | Op::Reset | Op::Trapv => name.to_string(),
        Op::Trap => format!("trap #${:X}", insn.extra.vector.unwrap_or(0)),
        Op::Stop => format!("stop {}", ea_text(src)),
        Op::Bra | Op::Bsr | Op::Bcc => {
            let mnemonic = if op == Op::Bcc {
                format!("b{}", insn.cond.map_or("?", cc_name))
            } else {
                name.to_string()
            };
            let suffix = if insn.length == 2 { ".s" } else { ".w" };
            let target = hex_upper(insn.target.unwrap_or(0), 8);
            format!("{mnemonic}{suffix} ${target}")
        }
        Op::Dbcc => format!(
            "db{} {}, ${}",
            cc_name(insn.cond.unwrap_or(0)),
            ea_text(dst),
            hex_upper(insn.target.unwrap_or(0), 8)
        ),
        Op::Scc => format!("s{}.b {}", cc_name(insn.cond.unwrap_or(0)), ea_text(dst)),
        Op::Moveq | Op::Exg | Op::Lea | Op::Btst | Op::Bchg | Op::Bclr | Op::Bset => {
            format!("{name} {}, {}", ea_text(src), ea_text(dst))
        }
        Op::Movem => {
            let mnemonic = sized_name(name, insn.size);
            let registers = register_list(insn.extra.regs.as_deref().unwrap_or_default());
            if insn.extra.to_mem == Some(true) {
                format!("{mnemonic} {registers}, {}", ea_text(dst))
            } else {
                format!("{mnemonic} {}, {registers}", ea_text(src))
            }
        }
        Op::Movep => format!(
            "{} {}, {}",
            sized_name(name, insn.size),
            ea_text(src),
            ea_text(dst)
        ),
        Op::OriCcr | Op::AndiCcr | Op::EoriCcr => {
            format!("{}.b {}, ccr", base_name(name), ea_text(src))
        }
        Op::OriSr | Op::AndiSr | Op::EoriSr => {
            format!("{}.w {}, sr", base_name(name), ea_text(src))
        }
        Op::MoveToCcr => format!("move.w {}, ccr", ea_text(src)),
        Op::MoveToSr => format!("move.w {}, sr", ea_text(src)),
        Op::MoveFromSr => format!("move.w sr, {}", ea_text(dst)),
        Op::MoveUsp => {
            if insn.extra.to_usp == Some(true) {
                format!("move {}, usp", ea_text(src))
            } else {
                format!("move usp, {}", ea_text(dst))
            }
        }
        Op::Link => format!(
            "link {}, #{}",
            ea_text(src),
            signed_text(i64::from(insn.extra.disp.unwrap_or(0)))
        ),
        Op::Unlk | Op::Pea => format!("{name} {}", ea_text(src)),
        Op::Jmp | Op::Jsr => match insn.target {
            Some(target) => format!("{name} ${}", hex_upper(target, 8)),
            None => format!("{name} {}", ea_text(src)),
        },
        Op::Chk | Op::Mulu | Op::Muls | Op::Divu | Op::Divs => {
            format!("{name}.w {}, {}", ea_text(src), ea_text(dst))
        }
        Op::Clr
        | Op::Neg
        | Op::Negx
        | Op::Not
        | Op::Tst
        | Op::Tas
        | Op::Nbcd
        | Op::Swap
        | Op::Ext => format!("{} {}", sized_name(name, insn.size), ea_text(dst)),
        Op::Move
        | Op::Movea
        | Op::Add
        | Op::Sub
        | Op::And
        | Op::Or
        | Op::Eor
        | Op::Cmp
        | Op::Adda
        | Op::Suba
        | Op::Cmpa
        | Op::Addi
        | Op::Subi
        | Op::Andi
        | Op::Ori
        | Op::Eori
        | Op::Cmpi
        | Op::Addq
        | Op::Subq
        | Op::Addx
        | Op::Subx
        | Op::Cmpm
        | Op::Abcd
        | Op::Sbcd
        | Op::Asl
        | Op::Asr
        | Op::Lsl
        | Op::Lsr
        | Op::Rol
        | Op::Ror
        | Op::Roxl
        | Op::Roxr => {
            let mnemonic = sized_name(name, insn.size);
            match (src, dst) {
                (Some(_), Some(_)) => format!("{mnemonic} {}, {}", ea_text(src), ea_text(dst)),
                (None, Some(_)) => format!("{mnemonic} {}", ea_text(dst)),
                (Some(_), None) => format!("{mnemonic} {}", ea_text(src)),
                (None, None) => mnemonic,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_bytes(bytes: &[u8]) -> Insn {
        let mut buffer = vec![0u8; 0x1000 + bytes.len() + 8];
        buffer[0x1000..0x1000 + bytes.len()].copy_from_slice(bytes);
        decode(&buffer, 0x1000)
    }

    fn text(bytes: &[u8]) -> String {
        format_insn(&decode_bytes(bytes))
    }

    #[test]
    fn names_round_trip() {
        for op in Op::ALL {
            assert_eq!(Op::from_name(op.name()), Some(*op));
        }
        for mode in Mode::ALL {
            assert_eq!(Mode::from_name(mode.name()), Some(*mode));
        }
        for flow in Flow::ALL {
            assert_eq!(Flow::from_name(flow.name()), Some(*flow));
        }
        assert_eq!(Op::ALL.len(), 84);
        assert_eq!(Mode::ALL.len(), 12);
        assert_eq!(Flow::ALL.len(), 11);
        assert_eq!(Op::from_name("bogus"), None);
        assert_eq!(Op::MoveFromSr.name(), "move_from_sr");
        assert_eq!(Flow::default(), Flow::Next);
    }

    #[test]
    fn ea_constructors_match_the_python_defaults() {
        let register = EA::with_reg(Mode::Areg, 3);
        let immediate = EA::imm(0xFFFF_FF80);

        assert_eq!(
            register,
            EA {
                reg: 3,
                ..EA::new(Mode::Areg)
            }
        );
        assert_eq!(register.disp, 0);
        assert!(!register.xareg && !register.xlong);
        assert_eq!((immediate.mode, immediate.value), (Mode::Imm, 0xFFFF_FF80));
    }

    #[test]
    fn insn_new_has_the_dataclass_defaults() {
        let insn = Insn::new(0x200, 4, Op::Nop);

        assert_eq!(
            (insn.addr, insn.length, insn.op, insn.size),
            (0x200, 4, Op::Nop, 0)
        );
        assert_eq!(
            (insn.src, insn.dst, insn.cond, insn.target),
            (None, None, None, None)
        );
        assert_eq!(insn.flow, Flow::Next);
        assert!(insn.extra.is_empty() && insn.words.is_empty());
    }

    #[test]
    fn extra_lists_keys_in_insertion_order() {
        let extra = Extra {
            to_mem: Some(false),
            regs: Some(vec![0, 9]),
            ..Extra::default()
        };

        assert!(!extra.is_empty());
        assert_eq!(
            extra.items(),
            vec![
                ("to_mem", ExtraValue::Bool(false)),
                ("regs", ExtraValue::Regs(&[0, 9])),
            ]
        );
        assert_eq!(extra.repr(), "{'to_mem': False, 'regs': [0, 9]}");
        assert_eq!(Extra::default().repr(), "{}");
    }

    #[test]
    fn extra_repr_covers_every_key() {
        let trap = decode_bytes(&[0x4E, 0x4F]).extra;
        let link = decode_bytes(&[0x4E, 0x56, 0xFF, 0xFC]).extra;
        let usp = decode_bytes(&[0x4E, 0x60]).extra;

        assert_eq!(trap.repr(), "{'vector': 15}");
        assert_eq!(link.repr(), "{'disp': -4}");
        assert_eq!(usp.repr(), "{'to_usp': True}");
        assert_eq!(usp.items(), vec![("to_usp", ExtraValue::Bool(true))]);
    }

    #[test]
    fn rts_and_nop() {
        let rts = decode_bytes(&[0x4E, 0x75]);

        assert_eq!((rts.op, rts.flow, rts.length), (Op::Rts, Flow::Ret, 2));
        assert_eq!(format_insn(&rts), "rts");
        assert_eq!(text(&[0x4E, 0x71]), "nop");
    }

    #[test]
    fn absolute_word_jump_keeps_the_sign_extended_target() {
        let jmp = decode_bytes(&[0x4E, 0xF8, 0x90, 0x00]);

        assert_eq!(jmp.target, Some(0xFFFF_9000));
        assert_eq!(jmp.flow, Flow::Jump);
        assert_eq!(format_insn(&jmp), "jmp $FFFF9000");
    }

    #[test]
    fn indirect_jumps_have_no_target() {
        let jsr = decode_bytes(&[0x4E, 0x90]);

        assert_eq!((jsr.flow, jsr.target), (Flow::Callind, None));
        assert_eq!(format_insn(&jsr), "jsr (a0)");
    }

    #[test]
    fn movem_predec_reverses_the_mask() {
        let movem = decode_bytes(&[0x48, 0xE7, 0xC0, 0x80]);

        assert_eq!(movem.extra.regs.as_deref(), Some(&[8u8, 1, 0][..]));
        assert_eq!(movem.extra.to_mem, Some(true));
        assert_eq!(format_insn(&movem), "movem.l a0/d1-d0, -(a7)");
    }

    #[test]
    fn movem_from_memory_lists_registers_ascending() {
        assert_eq!(
            text(&[0x4C, 0xDF, 0x7F, 0x03]),
            "movem.l (a7)+, d0-d1/a0-a6"
        );
    }

    #[test]
    fn branch_before_address_zero_wraps_to_32_bits() {
        let bra = decode(&[0x60, 0xFC], 0);

        assert_eq!(bra.target, Some(0xFFFF_FFFE));
        assert_eq!(format_insn(&bra), "bra.s $FFFFFFFE");
    }

    #[test]
    fn conditional_forms_carry_their_condition() {
        let dbf = decode_bytes(&[0x51, 0xC8, 0xFF, 0xFE]);
        let bne = decode_bytes(&[0x66, 0x00, 0x00, 0x10]);

        assert_eq!(
            (dbf.op, dbf.cond, dbf.flow),
            (Op::Dbcc, Some(1), Flow::Cond)
        );
        assert_eq!(format_insn(&dbf), "dbf d0, $00001000");
        assert_eq!(format_insn(&bne), "bne.w $00001012");
        assert_eq!(text(&[0x57, 0xC1]), "seq.b d1");
    }

    #[test]
    fn operand_texts_match_python() {
        assert_eq!(text(&[0x30, 0x30, 0x88, 0xFE]), "move.w (-$2,a0,a0.l), d0");
        assert_eq!(
            text(&[0x20, 0x3B, 0x10, 0x04]),
            "move.l ($00001006,pc,d1.w), d0"
        );
        assert_eq!(text(&[0x41, 0xFA, 0x00, 0x10]), "lea ($00001012,pc), a0");
        assert_eq!(text(&[0x22, 0x28, 0x00, 0x08]), "move.l ($8,a0), d1");
        assert_eq!(text(&[0x70, 0xFF]), "moveq #$FFFFFFFF, d0");
        assert_eq!(text(&[0x00, 0x7C, 0x07, 0x00]), "ori.w #$700, sr");
        assert_eq!(text(&[0x40, 0xC0]), "move.w sr, d0");
        assert_eq!(text(&[0xE3, 0x48]), "lsl.w #$1, d0");
        assert_eq!(text(&[0xE0, 0xD0]), "asr.w (a0)");
        assert_eq!(text(&[0xC1, 0x41]), "exg d0, d1");
        assert_eq!(text(&[0x01, 0x08, 0x00, 0x02]), "movep.w ($2,a0), d0");
    }

    #[test]
    fn short_reads_are_illegal() {
        let short = decode(&[0x4E, 0xF9, 0x00], 0);
        let empty = decode(&[0x4E], 0);

        assert_eq!(short.op, Op::Illegal);
        assert_eq!(short.words, vec![0x4EF9]);
        assert_eq!(format_insn(&short), "dc.w $4EF9");
        assert!(empty.words.is_empty());
        assert_eq!(format_insn(&empty), "illegal");
        assert_eq!(decode(&[0x4E, 0x75], -2).op, Op::Illegal);
    }

    #[test]
    fn invalid_encodings_are_illegal() {
        assert_eq!(decode_bytes(&[0x66, 0xFF, 0, 0, 0, 0]).op, Op::Illegal);
        assert_eq!(decode_bytes(&[0x81, 0x41]).op, Op::Illegal);
        assert_eq!(decode_bytes(&[0x4A, 0xFC]).flow, Flow::Illegal);
        assert_eq!(decode_bytes(&[0xA0, 0x00]).op, Op::Illegal);
    }

    #[test]
    fn longest_instruction_uses_four_extension_words() {
        let insn = decode_bytes(&[0x23, 0xFC, 0x12, 0x34, 0x56, 0x78, 0x00, 0xFF, 0x00, 0x00]);

        assert_eq!(insn.length, 10);
        assert_eq!(insn.words, vec![0x23FC, 0x1234, 0x5678, 0x00FF, 0x0000]);
        assert_eq!(format_insn(&insn), "move.l #$12345678, ($00FF0000).l");
    }

    #[test]
    fn mode_sets_contain_their_modes() {
        assert!(DATA_ALTERABLE.contains(Mode::Dreg));
        assert!(!MEMORY_ALTERABLE.contains(Mode::Dreg));
        assert!(ALL.contains(Mode::Areg) && !ALL_BUT_AREG.contains(Mode::Areg));
        assert!(MOVEM_FROM_MEMORY.contains(Mode::Postinc));
        assert!(!MOVEM_TO_MEMORY.contains(Mode::Postinc));
    }

    #[test]
    fn helpers_match_python() {
        assert_eq!(signed(0xFF, 8), -1);
        assert_eq!(signed(0x7FFF, 16), 0x7FFF);
        assert_eq!(mode_name(7, 5), None);
        assert_eq!(mode_name(6, 0), Some(Mode::Index));
        assert!(!allowed(7, 4, DATA_ALTERABLE));
        assert_eq!(shift_op(2, true), Op::Roxl);
        assert_eq!(movem_registers(0x8001, false), vec![0, 15]);
        assert_eq!(movem_registers(0x8001, true), vec![15, 0]);
        assert_eq!(signed_text(-16), "-$10");
        assert_eq!(sized_name("tst", 0), "tst");
        assert_eq!(register_list(&[]), "");
        assert_eq!(register_list(&[3]), "d3");
        assert_eq!(register_list(&[6, 7, 8, 9]), "d6-d7/a0-a1");
        assert_eq!(cc_name(16), "?");
        assert_eq!(base_name("eori_ccr"), "eori");
    }
}
