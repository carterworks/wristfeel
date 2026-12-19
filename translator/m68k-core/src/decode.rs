use crate::python::hex_upper;

macro_rules! named_enum {
    ($(#[$meta:meta])* pub enum $name:ident { $($variant:ident => $text:literal),* $(,)? }) => {
        $(#[$meta])*
        pub enum $name {
            $($variant),*
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),*];

            pub fn name(self) -> &'static str {
                match self {
                    $($name::$variant => $text),*
                }
            }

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
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum Flow {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EA {
    pub mode: Mode,
    pub reg: u8,
    pub disp: i32,
    pub xreg: u8,
    pub xareg: bool,
    pub xlong: bool,
    pub value: u32,
}

impl EA {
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

    pub fn with_reg(mode: Mode, reg: u8) -> EA {
        EA {
            reg,
            ..EA::new(mode)
        }
    }

    pub fn imm(value: u32) -> EA {
        EA {
            value,
            ..EA::new(Mode::Imm)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Extra {
    pub to_mem: Option<bool>,
    pub regs: Option<Vec<u8>>,
    pub vector: Option<u8>,
    pub disp: Option<i32>,
    pub to_usp: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraValue<'a> {
    Bool(bool),
    Int(i64),
    Regs(&'a [u8]),
}

impl Extra {
    pub fn is_empty(&self) -> bool {
        self.items().is_empty()
    }

    pub fn items(&self) -> Vec<(&'static str, ExtraValue<'_>)> {
        let mut items = Vec::new();
        if let Some(to_mem) = self.to_mem {
            items.push(("to_mem", ExtraValue::Bool(to_mem)));
        }
        if let Some(regs) = &self.regs {
            items.push(("regs", ExtraValue::Regs(regs)));
        }
        if let Some(vector) = self.vector {
            items.push(("vector", ExtraValue::Int(vector as i64)));
        }
        if let Some(disp) = self.disp {
            items.push(("disp", ExtraValue::Int(disp as i64)));
        }
        if let Some(to_usp) = self.to_usp {
            items.push(("to_usp", ExtraValue::Bool(to_usp)));
        }
        items
    }

    pub fn repr(&self) -> String {
        let entries: Vec<String> = self
            .items()
            .into_iter()
            .map(|(key, value)| {
                let text = match value {
                    ExtraValue::Bool(true) => "True".to_string(),
                    ExtraValue::Bool(false) => "False".to_string(),
                    ExtraValue::Int(number) => number.to_string(),
                    ExtraValue::Regs(regs) => format!(
                        "[{}]",
                        regs.iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                };
                format!("'{key}': {text}")
            })
            .collect();
        format!("{{{}}}", entries.join(", "))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Insn {
    pub addr: i64,
    pub length: u32,
    pub op: Op,
    pub size: u8,
    pub src: Option<EA>,
    pub dst: Option<EA>,
    pub cond: Option<u8>,
    pub target: Option<i64>,
    pub flow: Flow,
    pub extra: Extra,
    pub words: Vec<u16>,
}

impl Insn {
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

pub const CC_NAMES: [&str; 16] = [
    "t", "f", "hi", "ls", "cc", "cs", "ne", "eq", "vc", "vs", "pl", "mi", "ge", "lt", "gt", "le",
];

#[derive(Clone, Copy)]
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
        ][reg as usize];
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
        ][mode as usize],
    )
}

fn allowed(mode: u16, reg: u16, allowed: ModeSet) -> bool {
    mode_name(mode, reg).is_some_and(|name| allowed.contains(name))
}

struct Decoder<'a> {
    rom: &'a [u8],
    addr: i64,
    word: u16,
    pos: i64,
    words: Vec<u16>,
}

impl Decoder<'_> {
    fn read_word(&mut self) -> Result<u16, DecodeError> {
        let pos = self.pos;
        if pos < 0 || pos > self.rom.len() as i64 - 2 {
            return Err(DecodeError::Short);
        }
        let value = u16::from_be_bytes([self.rom[pos as usize], self.rom[pos as usize + 1]]);
        self.words.push(value);
        self.pos = pos + 2;
        Ok(value)
    }

    fn read_long(&mut self) -> Result<u32, DecodeError> {
        let high = self.read_word()? as u32;
        let low = self.read_word()? as u32;
        Ok((high << 16) | low)
    }

    fn read_immediate(&mut self, size: u8) -> Result<u32, DecodeError> {
        match size {
            1 => Ok(self.read_word()? as u32 & 0xFF),
            2 => Ok(self.read_word()? as u32),
            4 => self.read_long(),
            _ => Err(DecodeError::Bad),
        }
    }

    fn read_ea(&mut self, mode: u16, reg: u16, size: u8) -> Result<EA, DecodeError> {
        let name = mode_name(mode, reg).ok_or(DecodeError::Bad)?;
        let reg = reg as u8;
        match name {
            Mode::Dreg | Mode::Areg | Mode::Ind | Mode::Postinc | Mode::Predec => {
                Ok(EA::with_reg(name, reg))
            }
            Mode::Disp => Ok(EA {
                disp: signed(self.read_word()? as u32, 16),
                ..EA::with_reg(Mode::Disp, reg)
            }),
            Mode::Index => {
                let extension = self.read_word()?;
                Ok(EA {
                    disp: signed(extension as u32 & 0xFF, 8),
                    xreg: ((extension >> 12) & 7) as u8,
                    xareg: extension & 0x8000 != 0,
                    xlong: extension & 0x0800 != 0,
                    ..EA::with_reg(Mode::Index, reg)
                })
            }
            Mode::Absw => {
                let value = signed(self.read_word()? as u32, 16);
                Ok(EA {
                    value: value as u32,
                    ..EA::new(Mode::Absw)
                })
            }
            Mode::Absl => Ok(EA {
                value: self.read_long()?,
                ..EA::new(Mode::Absl)
            }),
            Mode::Pcdisp => {
                let extension_addr = self.pos;
                let displacement = signed(self.read_word()? as u32, 16);
                Ok(EA {
                    disp: displacement,
                    value: (extension_addr + displacement as i64) as u32,
                    ..EA::new(Mode::Pcdisp)
                })
            }
            Mode::Pcindex => {
                let extension_addr = self.pos;
                let extension = self.read_word()?;
                let displacement = signed(extension as u32 & 0xFF, 8);
                Ok(EA {
                    disp: displacement,
                    value: (extension_addr + displacement as i64) as u32,
                    xreg: ((extension >> 12) & 7) as u8,
                    xareg: extension & 0x8000 != 0,
                    xlong: extension & 0x0800 != 0,
                    ..EA::new(Mode::Pcindex)
                })
            }
            Mode::Imm => Ok(EA::imm(self.read_immediate(size)?)),
        }
    }

    fn insn(&self, op: Op) -> Insn {
        let mut words = Vec::with_capacity(1 + self.words.len());
        words.push(self.word);
        words.extend_from_slice(&self.words);
        Insn {
            words,
            ..Insn::new(self.addr, 2 + 2 * self.words.len() as u32, op)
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
        let size = SIZE_BY_FIELD[field as usize];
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
        [Op::Btst, Op::Bchg, Op::Bclr, Op::Bset][((self.word >> 6) & 3) as usize]
    }

    fn dynamic_bit(&mut self) -> Decoded {
        let op = self.bit_op();
        let set = if op == Op::Btst {
            ALL_BUT_AREG
        } else {
            DATA_ALTERABLE
        };
        let size = if self.mode() == 0 { 4 } else { 1 };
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
        let size = if self.mode() == 0 { 4 } else { 1 };
        let destination = self.checked_ea(set, size)?;
        Ok(self.sized(
            op,
            size,
            Some(EA::imm(bit_number as u32)),
            Some(destination),
        ))
    }

    fn movep(&mut self) -> Decoded {
        let mode = (self.word >> 6) & 3;
        let to_memory = mode >= 2;
        let size = if mode & 1 == 0 { 2 } else { 4 };
        let displacement = signed(self.read_word()? as u32, 16);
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
        let word = self.word;
        let n = (word >> 9) & 7;
        let g = (word >> 6) & 7;
        let mode = self.mode();
        let reg = self.reg() as u8;
        if g == 6 {
            let source = self.checked_ea(ALL_BUT_AREG, 2)?;
            return Ok(self.sized(
                Op::Chk,
                2,
                Some(source),
                Some(EA::with_reg(Mode::Dreg, n as u8)),
            ));
        }
        if g == 7 {
            let source = self.checked_ea(CONTROL, 4)?;
            return Ok(self.sized(
                Op::Lea,
                4,
                Some(source),
                Some(EA::with_reg(Mode::Areg, n as u8)),
            ));
        }
        if n <= 3 {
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
            let op = [Op::Negx, Op::Clr, Op::Neg, Op::Not][n as usize];
            return self.ea_operand(op, SIZE_BY_FIELD[g as usize], DATA_ALTERABLE);
        }
        if n == 4 {
            return match g {
                0 => self.ea_operand(Op::Nbcd, 1, DATA_ALTERABLE),
                1 => {
                    if mode == 0 {
                        return Ok(Insn {
                            dst: Some(EA::with_reg(Mode::Dreg, reg)),
                            ..self.insn(Op::Swap)
                        });
                    }
                    let source = self.checked_ea(CONTROL, 4)?;
                    Ok(self.sized(Op::Pea, 4, Some(source), None))
                }
                2 | 3 => {
                    let size = if g == 2 { 2 } else { 4 };
                    if mode == 0 {
                        return Ok(self.sized(
                            Op::Ext,
                            size,
                            None,
                            Some(EA::with_reg(Mode::Dreg, reg)),
                        ));
                    }
                    self.movem(size, true)
                }
                _ => Err(DecodeError::Bad),
            };
        }
        if n == 5 {
            if g <= 2 {
                return self.ea_operand(Op::Tst, SIZE_BY_FIELD[g as usize], DATA_ALTERABLE);
            }
            if g == 3 {
                if word == 0x4AFC {
                    return Err(DecodeError::Bad);
                }
                return self.ea_operand(Op::Tas, 1, DATA_ALTERABLE);
            }
            return Err(DecodeError::Bad);
        }
        if n == 6 {
            if g == 2 || g == 3 {
                return self.movem(if g == 2 { 2 } else { 4 }, false);
            }
            return Err(DecodeError::Bad);
        }
        match g {
            1 => self.line4_misc(),
            2 => self.jump(Op::Jsr, Flow::Call, Flow::Callind),
            3 => self.jump(Op::Jmp, Flow::Jump, Flow::Jumpind),
            _ => Err(DecodeError::Bad),
        }
    }

    fn jump(&mut self, op: Op, direct: Flow, indirect: Flow) -> Decoded {
        let source = self.checked_ea(CONTROL, 4)?;
        let insn = self.sized(op, 0, Some(source), None);
        if matches!(source.mode, Mode::Absw | Mode::Absl | Mode::Pcdisp) {
            return Ok(Insn {
                target: Some(source.value as i64),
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
                let displacement = signed(self.read_word()? as u32, 16);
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
            _ => match word {
                0x4E70 => Ok(self.insn(Op::Reset)),
                0x4E71 => Ok(self.insn(Op::Nop)),
                0x4E72 => {
                    let value = self.read_word()?;
                    Ok(Insn {
                        flow: Flow::Stop,
                        ..self.sized(Op::Stop, 2, Some(EA::imm(value as u32)), None)
                    })
                }
                0x4E73 => Ok(Insn {
                    flow: Flow::Rte,
                    ..self.insn(Op::Rte)
                }),
                0x4E75 => Ok(Insn {
                    flow: Flow::Ret,
                    ..self.insn(Op::Rts)
                }),
                0x4E76 => Ok(self.insn(Op::Trapv)),
                0x4E77 => Ok(Insn {
                    flow: Flow::Ret,
                    ..self.insn(Op::Rtr)
                }),
                _ => Err(DecodeError::Bad),
            },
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
        (self.addr + 2 + displacement as i64) & 0xFFFF_FFFF
    }

    fn line5(&mut self) -> Decoded {
        let word = self.word;
        if word & 0x00C0 == 0x00C0 {
            let condition = ((word >> 8) & 0xF) as u8;
            if word & 0x00F8 == 0x00C8 {
                let displacement = signed(self.read_word()? as u32, 16);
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
        let size = SIZE_BY_FIELD[((word >> 6) & 3) as usize];
        let set = if size == 1 {
            DATA_ALTERABLE
        } else {
            DATA_ALTERABLE.with(&[Mode::Areg])
        };
        let (mode, reg) = (self.mode(), self.reg());
        if !allowed(mode, reg, set) {
            return Err(DecodeError::Bad);
        }
        let count = match self.high_reg() {
            0 => 8,
            count => count as u32,
        };
        let destination = self.read_ea(mode, reg, size)?;
        Ok(self.sized(op, size, Some(EA::imm(count)), Some(destination)))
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
            signed(self.read_word()? as u32, 16)
        } else {
            signed(word as u32 & 0xFF, 8)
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
        let immediate = word as u32 & 0xFF;
        let value = if immediate & 0x80 != 0 {
            immediate | 0xFFFF_FF00
        } else {
            immediate
        };
        Ok(self.sized(
            Op::Moveq,
            4,
            Some(EA::imm(value)),
            Some(EA::with_reg(Mode::Dreg, self.high_reg())),
        ))
    }

    fn muldiv(&mut self, op: Op, set: ModeSet, size: u8, destination_mode: Mode) -> Decoded {
        let source = self.checked_ea(set, size)?;
        let destination = EA::with_reg(destination_mode, self.high_reg());
        Ok(self.sized(op, size, Some(source), Some(destination)))
    }

    fn line8(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        if g <= 2 {
            return self.alu_er(Op::Or, SIZE_BY_FIELD[g as usize], ALL_BUT_AREG);
        }
        if g == 3 || g == 7 {
            let op = if g == 3 { Op::Divu } else { Op::Divs };
            return self.muldiv(op, ALL_BUT_AREG, 2, Mode::Dreg);
        }
        let size = SIZE_BY_FIELD[(g - 4) as usize];
        if g == 4 && (mode == 0 || mode == 1) {
            return Ok(self.register_pair(Op::Sbcd, 1, mode == 1));
        }
        // PACK shadows OR.W Dn,Dm and UNPK shadows OR.L Dn,Dm; neither exists on the 68000.
        if (g == 5 || g == 6) && mode == 0 {
            return Err(DecodeError::Bad);
        }
        self.alu_re(Op::Or, size)
    }

    fn arithmetic_line(&mut self, op: Op, address_op: Op, extend_op: Op) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        if g <= 2 {
            let size = SIZE_BY_FIELD[g as usize];
            return self.alu_er(op, size, if size == 1 { ALL_BUT_AREG } else { ALL });
        }
        if g == 3 || g == 7 {
            let size = if g == 3 { 2 } else { 4 };
            return self.muldiv(address_op, ALL, size, Mode::Areg);
        }
        let size = SIZE_BY_FIELD[(g - 4) as usize];
        if mode == 0 || mode == 1 {
            return Ok(self.register_pair(extend_op, size, mode == 1));
        }
        self.alu_re(op, size)
    }

    fn line_b(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        if g <= 2 {
            let size = SIZE_BY_FIELD[g as usize];
            return self.alu_er(Op::Cmp, size, if size == 1 { ALL_BUT_AREG } else { ALL });
        }
        if g == 3 || g == 7 {
            let size = if g == 3 { 2 } else { 4 };
            return self.muldiv(Op::Cmpa, ALL, size, Mode::Areg);
        }
        let size = SIZE_BY_FIELD[(g - 4) as usize];
        if mode == 1 {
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

    fn line_c(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        let reg = self.reg() as u8;
        let high = self.high_reg();
        if g <= 2 {
            return self.alu_er(Op::And, SIZE_BY_FIELD[g as usize], ALL_BUT_AREG);
        }
        if g == 3 || g == 7 {
            let op = if g == 3 { Op::Mulu } else { Op::Muls };
            return self.muldiv(op, ALL_BUT_AREG, 2, Mode::Dreg);
        }
        if g == 4 && (mode == 0 || mode == 1) {
            return Ok(self.register_pair(Op::Abcd, 1, mode == 1));
        }
        let exchange = match (g, mode) {
            (5, 0) => Some((Mode::Dreg, Mode::Dreg)),
            (5, 1) => Some((Mode::Areg, Mode::Areg)),
            (6, 1) => Some((Mode::Dreg, Mode::Areg)),
            _ => None,
        };
        if let Some((source_mode, destination_mode)) = exchange {
            return Ok(Insn {
                src: Some(EA::with_reg(source_mode, high)),
                dst: Some(EA::with_reg(destination_mode, reg)),
                ..self.insn(Op::Exg)
            });
        }
        self.alu_re(Op::And, SIZE_BY_FIELD[(g - 4) as usize])
    }

    fn line_e(&mut self) -> Decoded {
        let word = self.word;
        let left = word & 0x0100 != 0;
        if word & 0x00C0 != 0x00C0 {
            let size = SIZE_BY_FIELD[((word >> 6) & 3) as usize];
            let op = shift_op((word >> 3) & 3, left);
            let source = if word & 0x0020 != 0 {
                EA::with_reg(Mode::Dreg, self.high_reg())
            } else {
                EA::imm(match self.high_reg() {
                    0 => 8,
                    count => count as u32,
                })
            };
            return Ok(self.sized(
                op,
                size,
                Some(source),
                Some(EA::with_reg(Mode::Dreg, self.reg() as u8)),
            ));
        }
        if word & 0x0800 != 0 {
            return Err(DecodeError::Bad);
        }
        let (mode, reg) = (self.mode(), self.reg());
        if !allowed(mode, reg, MEMORY_ALTERABLE) {
            return Err(DecodeError::Bad);
        }
        let op = shift_op((word >> 9) & 3, left);
        let destination = self.read_ea(mode, reg, 2)?;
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

fn shift_op(shift_type: u16, left: bool) -> Op {
    match (shift_type, left) {
        (0, false) => Op::Asr,
        (0, true) => Op::Asl,
        (1, false) => Op::Lsr,
        (1, true) => Op::Lsl,
        (2, false) => Op::Roxr,
        (2, true) => Op::Roxl,
        (_, false) => Op::Ror,
        (_, true) => Op::Rol,
    }
}

fn movem_registers(register_mask: u16, predec: bool) -> Vec<u8> {
    (0..16u8)
        .filter(|bit| register_mask & (1 << bit) != 0)
        .map(|bit| if predec { 15 - bit } else { bit })
        .collect()
}

pub fn decode(rom: &[u8], addr: i64) -> Insn {
    if addr < 0 || addr > rom.len() as i64 - 2 {
        return Insn::illegal(addr, Vec::new());
    }
    let word = u16::from_be_bytes([rom[addr as usize], rom[addr as usize + 1]]);
    let mut decoder = Decoder {
        rom,
        addr,
        word,
        pos: addr + 2,
        words: Vec::new(),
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
        Mode::Disp => format!("({},a{reg})", signed_text(operand.disp as i64)),
        Mode::Index => format!(
            "({},a{reg},{})",
            signed_text(operand.disp as i64),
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

fn register_list(registers: &[u8]) -> String {
    let Some((&first, rest)) = registers.split_first() else {
        return String::new();
    };
    let name = |register: u8| {
        if register >= 8 {
            format!("a{}", register - 8)
        } else {
            format!("d{register}")
        }
    };
    let ascending = registers.len() == 1 || registers[1] > registers[0];
    let mut runs = Vec::new();
    let (mut start, mut previous) = (first, first);
    for &register in rest {
        let same_class = (register >= 8) == (previous >= 8);
        let follows = if ascending {
            register as i32 == previous as i32 + 1
        } else {
            register as i32 == previous as i32 - 1
        };
        if same_class && follows {
            previous = register;
            continue;
        }
        runs.push((start, previous));
        start = register;
        previous = register;
    }
    runs.push((start, previous));
    runs.iter()
        .map(|&(first, last)| {
            if first == last {
                name(first)
            } else {
                format!("{}-{}", name(first), name(last))
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn cc_name(cond: u8) -> &'static str {
    CC_NAMES.get(cond as usize).copied().unwrap_or("?")
}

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
            let mnemonic = match op {
                Op::Bra => "bra".to_string(),
                Op::Bsr => "bsr".to_string(),
                _ => format!("b{}", insn.cond.map_or("?", cc_name)),
            };
            let suffix = if insn.length == 2 { ".s" } else { ".w" };
            format!(
                "{mnemonic}{suffix} ${}",
                hex_upper(insn.target.unwrap_or(0), 8)
            )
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
            let mnemonic = sized_name("movem", insn.size);
            let registers = register_list(insn.extra.regs.as_deref().unwrap_or(&[]));
            if insn.extra.to_mem == Some(true) {
                format!("{mnemonic} {registers}, {}", ea_text(dst))
            } else {
                format!("{mnemonic} {}, {registers}", ea_text(src))
            }
        }
        Op::Movep => format!(
            "{} {}, {}",
            sized_name("movep", insn.size),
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
            signed_text(insn.extra.disp.unwrap_or(0) as i64)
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
        | Op::Ext => {
            format!("{} {}", sized_name(name, insn.size), ea_text(dst))
        }
        _ => {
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

fn base_name(name: &str) -> &str {
    name.split('_').next().unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_bytes(bytes: &[u8]) -> Insn {
        let mut buffer = vec![0u8; 0x1000 + bytes.len() + 8];
        buffer[0x1000..0x1000 + bytes.len()].copy_from_slice(bytes);
        decode(&buffer, 0x1000)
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
    }

    #[test]
    fn rts_and_nop() {
        let rts = decode_bytes(&[0x4E, 0x75]);
        assert_eq!((rts.op, rts.flow, rts.length), (Op::Rts, Flow::Ret, 2));
        assert_eq!(format_insn(&rts), "rts");
        assert_eq!(format_insn(&decode_bytes(&[0x4E, 0x71])), "nop");
    }

    #[test]
    fn absolute_word_jump_keeps_the_sign_extended_target() {
        let jmp = decode_bytes(&[0x4E, 0xF8, 0x90, 0x00]);
        assert_eq!(jmp.target, Some(0xFFFF_9000));
        assert_eq!(jmp.flow, Flow::Jump);
        assert_eq!(format_insn(&jmp), "jmp $FFFF9000");
    }

    #[test]
    fn movem_predec_reverses_the_mask() {
        let movem = decode_bytes(&[0x48, 0xE7, 0xC0, 0x80]);
        assert_eq!(movem.extra.regs.as_deref(), Some(&[8u8, 1, 0][..]));
        assert_eq!(movem.extra.to_mem, Some(true));
        assert_eq!(format_insn(&movem), "movem.l a0/d1-d0, -(a7)");
        assert_eq!(movem.extra.repr(), "{'to_mem': True, 'regs': [8, 1, 0]}");
    }

    #[test]
    fn branch_before_address_zero_wraps_to_32_bits() {
        let bra = decode(&[0x60, 0xFC], 0);
        assert_eq!(bra.target, Some(0xFFFF_FFFE));
        assert_eq!(format_insn(&bra), "bra.s $FFFFFFFE");
    }

    #[test]
    fn short_reads_are_illegal() {
        let short = decode(&[0x4E, 0xF9, 0x00], 0);
        assert_eq!(short.op, Op::Illegal);
        assert_eq!(short.words, vec![0x4EF9]);
        assert_eq!(format_insn(&short), "dc.w $4EF9");
        let empty = decode(&[0x4E], 0);
        assert!(empty.words.is_empty());
        assert_eq!(format_insn(&empty), "illegal");
        assert_eq!(decode(&[0x4E, 0x75], -2).op, Op::Illegal);
    }

    #[test]
    fn bcc_long_form_is_invalid_on_the_68000() {
        assert_eq!(decode_bytes(&[0x66, 0xFF, 0, 0, 0, 0]).op, Op::Illegal);
    }
}
