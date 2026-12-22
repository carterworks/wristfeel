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
                $variant
            ),*
        }

        impl $name {
            pub fn name(self) -> &'static str {
                match self {
                    $($name::$variant => $text),*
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Flow {
    #[default]
    Next,
    Call,
    Callind,
    Jump,
    Jumpind,
    Cond,
    Ret,
    Rte,
    Trap,
    Stop,
    Illegal,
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
