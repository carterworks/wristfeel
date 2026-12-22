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

named_enum! {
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
        }
    }

    fn src(self, operand: EA) -> Insn {
        Insn {
            src: Some(operand),
            ..self
        }
    }

    fn dst(self, operand: EA) -> Insn {
        Insn {
            dst: Some(operand),
            ..self
        }
    }

    fn flow(self, flow: Flow) -> Insn {
        Insn { flow, ..self }
    }

    fn target(self, target: i64) -> Insn {
        Insn {
            target: Some(target),
            ..self
        }
    }

    fn cond(self, condition: u8) -> Insn {
        Insn {
            cond: Some(condition),
            ..self
        }
    }

    fn extra(mut self, set: impl FnOnce(&mut Extra)) -> Insn {
        set(&mut self.extra);
        self
    }

    fn illegal(addr: i64) -> Insn {
        Insn {
            flow: Flow::Illegal,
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
const ALTERABLE: ModeSet = DATA_ALTERABLE.with(&[Mode::Areg]);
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

fn size_of_field(field: u16) -> u8 {
    1 << field
}

/// An address register has no byte to read or write.
fn without_areg_bytes(set: ModeSet, size: u8) -> ModeSet {
    if size == 1 {
        set.without(&[Mode::Areg])
    } else {
        set
    }
}

fn pair_mode(mode: u16) -> Mode {
    if mode == 1 { Mode::Predec } else { Mode::Dreg }
}

fn word_or_long(long: bool) -> u8 {
    if long { 4 } else { 2 }
}

const SHIFT_OPS: [[Op; 2]; 4] = [
    [Op::Asr, Op::Asl],
    [Op::Lsr, Op::Lsl],
    [Op::Roxr, Op::Roxl],
    [Op::Ror, Op::Rol],
];

/// `None` is a word the 68000 has no instruction for.
type Decoded = Option<Insn>;

fn signed(value: u32, bits: u32) -> i32 {
    ((value << (32 - bits)) as i32) >> (32 - bits)
}

/// By the mode field; mode 7 goes on by the register field.
const MODES: [Mode; 12] = [
    Mode::Dreg,
    Mode::Areg,
    Mode::Ind,
    Mode::Postinc,
    Mode::Predec,
    Mode::Disp,
    Mode::Index,
    Mode::Absw,
    Mode::Absl,
    Mode::Pcdisp,
    Mode::Pcindex,
    Mode::Imm,
];

fn mode_name(mode: u16, reg: u16) -> Option<Mode> {
    let index = if mode == 7 { 7 + reg } else { mode };
    MODES.get(usize::from(index)).copied()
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

struct Decoder<'a> {
    rom: &'a [u8],
    addr: i64,
    word: u16,
    pos: i64,
}

impl Decoder<'_> {
    fn read_word(&mut self) -> Option<u16> {
        let pos = self.pos;
        if pos < 0 || pos > self.rom.len() as i64 - 2 {
            return None;
        }
        let start = pos as usize;
        let value = u16::from_be_bytes([self.rom[start], self.rom[start + 1]]);
        self.pos = pos + 2;
        Some(value)
    }

    fn read_displacement(&mut self) -> Option<i32> {
        Some(signed(u32::from(self.read_word()?), 16))
    }

    fn read_long(&mut self) -> Option<u32> {
        let high = u32::from(self.read_word()?);
        let low = u32::from(self.read_word()?);
        Some((high << 16) | low)
    }

    fn read_immediate(&mut self, size: u8) -> Option<u32> {
        match size {
            1 => Some(u32::from(self.read_word()?) & 0xFF),
            2 => Some(u32::from(self.read_word()?)),
            4 => self.read_long(),
            _ => None,
        }
    }

    fn read_index(&mut self, ea: EA) -> Option<EA> {
        let extension = self.read_word()?;
        Some(EA {
            disp: signed(u32::from(extension) & 0xFF, 8),
            xreg: ((extension >> 12) & 7) as u8,
            xareg: extension & 0x8000 != 0,
            xlong: extension & 0x0800 != 0,
            ..ea
        })
    }

    fn read_ea(&mut self, mode: u16, reg: u16, size: u8) -> Option<EA> {
        let name = mode_name(mode, reg)?;
        let reg = reg as u8;
        match name {
            Mode::Dreg | Mode::Areg | Mode::Ind | Mode::Postinc | Mode::Predec => {
                Some(EA::with_reg(name, reg))
            }
            Mode::Disp => Some(EA {
                disp: self.read_displacement()?,
                ..EA::with_reg(Mode::Disp, reg)
            }),
            Mode::Index => self.read_index(EA::with_reg(Mode::Index, reg)),
            Mode::Absw => Some(EA {
                value: self.read_displacement()? as u32,
                ..EA::new(Mode::Absw)
            }),
            Mode::Absl => Some(EA {
                value: self.read_long()?,
                ..EA::new(Mode::Absl)
            }),
            Mode::Pcdisp => {
                let extension_addr = self.pos;
                let displacement = self.read_displacement()?;
                Some(EA {
                    disp: displacement,
                    value: (extension_addr + i64::from(displacement)) as u32,
                    ..EA::new(Mode::Pcdisp)
                })
            }
            Mode::Pcindex => {
                let extension_addr = self.pos;
                let ea = self.read_index(EA::new(Mode::Pcindex))?;
                Some(EA {
                    value: (extension_addr + i64::from(ea.disp)) as u32,
                    ..ea
                })
            }
            Mode::Imm => Some(EA::imm(self.read_immediate(size)?)),
        }
    }

    fn insn(&self, op: Op) -> Insn {
        Insn::new(self.addr, (self.pos - self.addr) as u32, op)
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

    fn checked_ea(&mut self, set: ModeSet, size: u8) -> Option<EA> {
        let (mode, reg) = (self.mode(), self.reg());
        if !allowed(mode, reg, set) {
            return None;
        }
        self.read_ea(mode, reg, size)
    }

    fn ea_operand(&mut self, op: Op, size: u8, set: ModeSet) -> Decoded {
        let operand = self.checked_ea(set, size)?;
        Some(self.sized(op, size, None, Some(operand)))
    }

    fn ea_source(&mut self, op: Op, size: u8, set: ModeSet) -> Decoded {
        let operand = self.checked_ea(set, size)?;
        Some(self.sized(op, size, Some(operand), None))
    }

    fn immediate_ea(&mut self, op: Op) -> Decoded {
        let field = (self.word >> 6) & 3;
        if field == 3 {
            return None;
        }
        let size = size_of_field(field);
        let value = EA::imm(self.read_immediate(size)?);
        Some(self.ea_operand(op, size, DATA_ALTERABLE)?.src(value))
    }

    fn immediate_special(&mut self, op: Op, size: u8) -> Decoded {
        let value = self.read_immediate(size)?;
        Some(self.sized(op, size, Some(EA::imm(value)), None))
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
        self.register_to_ea(op, self.bit_size(), set)
    }

    fn static_bit(&mut self) -> Decoded {
        let op = self.bit_op();
        let bit_number = EA::imm(u32::from(self.read_word()?));
        let set = if op == Op::Btst {
            DATA_ALTERABLE.with(&[Mode::Pcdisp, Mode::Pcindex])
        } else {
            DATA_ALTERABLE
        };
        Some(self.ea_operand(op, self.bit_size(), set)?.src(bit_number))
    }

    fn movep(&mut self) -> Decoded {
        let to_memory = self.word & 0x80 != 0;
        let size = word_or_long(self.word & 0x40 != 0);
        let memory = EA {
            disp: self.read_displacement()?,
            ..EA::with_reg(Mode::Disp, self.reg() as u8)
        };
        let data = EA::with_reg(Mode::Dreg, self.high_reg());
        let (source, destination) = if to_memory {
            (data, memory)
        } else {
            (memory, data)
        };
        let insn = self.sized(Op::Movep, size, Some(source), Some(destination));
        Some(insn.extra(|extra| extra.to_mem = Some(to_memory)))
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
            _ => None,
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
        if !allowed(source_mode, source_reg, without_areg_bytes(ALL, size))
            || !allowed(
                destination_mode,
                destination_reg,
                without_areg_bytes(ALTERABLE, size),
            )
        {
            return None;
        }
        let source = self.read_ea(source_mode, source_reg, size)?;
        let destination = self.read_ea(destination_mode, destination_reg, size)?;
        let op = if destination_mode == 1 {
            Op::Movea
        } else {
            Op::Move
        };
        Some(self.sized(op, size, Some(source), Some(destination)))
    }

    fn ea_to_register(&mut self, op: Op, size: u8, set: ModeSet, register: Mode) -> Decoded {
        let source = self.checked_ea(set, size)?;
        let destination = EA::with_reg(register, self.high_reg());
        Some(self.sized(op, size, Some(source), Some(destination)))
    }

    fn register_to_ea(&mut self, op: Op, size: u8, set: ModeSet) -> Decoded {
        let destination = self.checked_ea(set, size)?;
        let source = EA::with_reg(Mode::Dreg, self.high_reg());
        Some(self.sized(op, size, Some(source), Some(destination)))
    }

    fn sized_ea_to_register(&mut self, op: Op, field: u16) -> Decoded {
        let size = size_of_field(field);
        self.ea_to_register(op, size, without_areg_bytes(ALL, size), Mode::Dreg)
    }

    fn register_pair(&self, op: Op, size: u8, mode: Mode) -> Insn {
        let source = EA::with_reg(mode, self.reg() as u8);
        let destination = EA::with_reg(mode, self.high_reg());
        self.sized(op, size, Some(source), Some(destination))
    }

    fn line4(&mut self) -> Decoded {
        let n = (self.word >> 9) & 7;
        let g = (self.word >> 6) & 7;
        if g == 6 {
            return self.ea_to_register(Op::Chk, 2, ALL_BUT_AREG, Mode::Dreg);
        }
        if g == 7 {
            return self.ea_to_register(Op::Lea, 4, CONTROL, Mode::Areg);
        }
        match n {
            0..=3 => self.line4_unary(n, g),
            4 => self.line4_group4(g),
            5 => self.line4_tst(g),
            6 if g == 2 || g == 3 => self.movem(word_or_long(g == 3), false),
            7 => match g {
                1 => self.line4_misc(),
                2 => self.jump(Op::Jsr, Flow::Call, Flow::Callind),
                3 => self.jump(Op::Jmp, Flow::Jump, Flow::Jumpind),
                _ => None,
            },
            _ => None,
        }
    }

    fn line4_unary(&mut self, n: u16, g: u16) -> Decoded {
        if g == 3 {
            return match n {
                0 => self.ea_operand(Op::MoveFromSr, 2, DATA_ALTERABLE),
                2 => self.ea_source(Op::MoveToCcr, 2, ALL_BUT_AREG),
                3 => self.ea_source(Op::MoveToSr, 2, ALL_BUT_AREG),
                _ => None,
            };
        }
        if g > 2 {
            return None;
        }
        let op = [Op::Negx, Op::Clr, Op::Neg, Op::Not][usize::from(n)];
        self.ea_operand(op, size_of_field(g), DATA_ALTERABLE)
    }

    fn line4_group4(&mut self, g: u16) -> Decoded {
        let mode = self.mode();
        let register = EA::with_reg(Mode::Dreg, self.reg() as u8);
        match g {
            0 => self.ea_operand(Op::Nbcd, 1, DATA_ALTERABLE),
            1 if mode == 0 => Some(self.insn(Op::Swap).dst(register)),
            1 => self.ea_source(Op::Pea, 4, CONTROL),
            2 | 3 => {
                let size = word_or_long(g == 3);
                if mode == 0 {
                    return Some(self.sized(Op::Ext, size, None, Some(register)));
                }
                self.movem(size, true)
            }
            _ => None,
        }
    }

    fn line4_tst(&mut self, g: u16) -> Decoded {
        match g {
            0..=2 => self.ea_operand(Op::Tst, size_of_field(g), DATA_ALTERABLE),
            3 if self.word == 0x4AFC => None,
            3 => self.ea_operand(Op::Tas, 1, DATA_ALTERABLE),
            _ => None,
        }
    }

    fn jump(&mut self, op: Op, direct: Flow, indirect: Flow) -> Decoded {
        let source = self.checked_ea(CONTROL, 4)?;
        let insn = self.insn(op).src(source);
        if matches!(source.mode, Mode::Absw | Mode::Absl | Mode::Pcdisp) {
            return Some(insn.target(i64::from(source.value)).flow(direct));
        }
        Some(insn.flow(indirect))
    }

    fn line4_misc(&mut self) -> Decoded {
        let low = self.word & 0xFF;
        let register = EA::with_reg(Mode::Areg, self.reg() as u8);
        Some(match low {
            0x40..=0x4F => {
                let insn = self.insn(Op::Trap).flow(Flow::Trap);
                insn.extra(|extra| extra.vector = Some((low & 0xF) as u8))
            }
            0x50..=0x57 => {
                let displacement = self.read_displacement()?;
                let insn = self.insn(Op::Link).src(register);
                insn.extra(|extra| extra.disp = Some(displacement))
            }
            0x58..=0x5F => self.insn(Op::Unlk).src(register),
            0x60..=0x67 => {
                let insn = self.insn(Op::MoveUsp).src(register);
                insn.extra(|extra| extra.to_usp = Some(true))
            }
            0x68..=0x6F => {
                let insn = self.insn(Op::MoveUsp).dst(register);
                insn.extra(|extra| extra.to_usp = Some(false))
            }
            0x70 => self.insn(Op::Reset),
            0x71 => self.insn(Op::Nop),
            0x72 => self.immediate_special(Op::Stop, 2)?.flow(Flow::Stop),
            0x73 => self.insn(Op::Rte).flow(Flow::Rte),
            0x75 => self.insn(Op::Rts).flow(Flow::Ret),
            0x76 => self.insn(Op::Trapv),
            0x77 => self.insn(Op::Rtr).flow(Flow::Ret),
            _ => return None,
        })
    }

    fn movem(&mut self, size: u8, to_memory: bool) -> Decoded {
        let register_mask = self.read_word()?;
        let insn = if to_memory {
            self.ea_operand(Op::Movem, size, MOVEM_TO_MEMORY)?
        } else {
            self.ea_source(Op::Movem, size, MOVEM_FROM_MEMORY)?
        };
        let predec = self.mode() == 4;
        Some(insn.extra(|extra| {
            extra.to_mem = Some(to_memory);
            extra.regs = Some(movem_registers(register_mask, predec));
        }))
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
                let displacement = self.read_displacement()?;
                let counter = EA::with_reg(Mode::Dreg, self.reg() as u8);
                let insn = self.insn(Op::Dbcc).cond(condition).dst(counter);
                let target = self.branch_target(displacement);
                return Some(insn.target(target).flow(Flow::Cond));
            }
            return Some(self.ea_operand(Op::Scc, 1, DATA_ALTERABLE)?.cond(condition));
        }
        let op = if word & 0x0100 != 0 {
            Op::Subq
        } else {
            Op::Addq
        };
        let size = size_of_field((word >> 6) & 3);
        let count = EA::imm(self.quick_count());
        let insn = self.ea_operand(op, size, without_areg_bytes(ALTERABLE, size))?;
        Some(insn.src(count))
    }

    fn line6(&mut self) -> Decoded {
        let word = self.word;
        // Musashi gives the 68020 Bcc.L encoding priority, so it marks every
        // 0x6?FF word as a 68020-only instruction and thus invalid on a 68000.
        if word & 0x00FF == 0x00FF {
            return None;
        }
        let condition = ((word >> 8) & 0xF) as u8;
        let displacement = if word & 0x00FF == 0 {
            self.read_displacement()?
        } else {
            signed(u32::from(word) & 0xFF, 8)
        };
        let target = self.branch_target(displacement);
        Some(match condition {
            0 => self.insn(Op::Bra).target(target).flow(Flow::Jump),
            1 => self.insn(Op::Bsr).target(target).flow(Flow::Call),
            _ => {
                let insn = self.insn(Op::Bcc).cond(condition);
                insn.target(target).flow(Flow::Cond)
            }
        })
    }

    fn line7(&mut self) -> Decoded {
        if self.word & 0x0100 != 0 {
            return None;
        }
        let value = signed(u32::from(self.word) & 0xFF, 8) as u32;
        let destination = EA::with_reg(Mode::Dreg, self.high_reg());
        Some(self.sized(Op::Moveq, 4, Some(EA::imm(value)), Some(destination)))
    }

    fn line8(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        match g {
            0..=2 => self.ea_to_register(Op::Or, size_of_field(g), ALL_BUT_AREG, Mode::Dreg),
            3 => self.ea_to_register(Op::Divu, 2, ALL_BUT_AREG, Mode::Dreg),
            7 => self.ea_to_register(Op::Divs, 2, ALL_BUT_AREG, Mode::Dreg),
            4 if mode <= 1 => Some(self.register_pair(Op::Sbcd, 1, pair_mode(mode))),
            // PACK shadows OR.W Dn,Dm and UNPK shadows OR.L Dn,Dm; neither exists on the 68000.
            5 | 6 if mode == 0 => None,
            _ => self.register_to_ea(Op::Or, size_of_field(g - 4), MEMORY_ALTERABLE),
        }
    }

    fn arithmetic_line(&mut self, op: Op, address_op: Op, extend_op: Op) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        match g {
            0..=2 => self.sized_ea_to_register(op, g),
            3 => self.ea_to_register(address_op, 2, ALL, Mode::Areg),
            7 => self.ea_to_register(address_op, 4, ALL, Mode::Areg),
            _ => {
                let size = size_of_field(g - 4);
                if mode <= 1 {
                    return Some(self.register_pair(extend_op, size, pair_mode(mode)));
                }
                self.register_to_ea(op, size, MEMORY_ALTERABLE)
            }
        }
    }

    fn line_b(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        match g {
            0..=2 => self.sized_ea_to_register(Op::Cmp, g),
            3 => self.ea_to_register(Op::Cmpa, 2, ALL, Mode::Areg),
            7 => self.ea_to_register(Op::Cmpa, 4, ALL, Mode::Areg),
            _ => {
                let size = size_of_field(g - 4);
                if self.mode() == 1 {
                    return Some(self.register_pair(Op::Cmpm, size, Mode::Postinc));
                }
                self.register_to_ea(Op::Eor, size, DATA_ALTERABLE)
            }
        }
    }

    fn exchange(&self, high: Mode, low: Mode) -> Insn {
        let (high, low) = (
            EA::with_reg(high, self.high_reg()),
            EA::with_reg(low, self.reg() as u8),
        );
        self.insn(Op::Exg).src(high).dst(low)
    }

    fn line_c(&mut self) -> Decoded {
        let g = (self.word >> 6) & 7;
        let mode = self.mode();
        match (g, mode) {
            (0..=2, _) => self.ea_to_register(Op::And, size_of_field(g), ALL_BUT_AREG, Mode::Dreg),
            (3, _) => self.ea_to_register(Op::Mulu, 2, ALL_BUT_AREG, Mode::Dreg),
            (7, _) => self.ea_to_register(Op::Muls, 2, ALL_BUT_AREG, Mode::Dreg),
            (4, 0 | 1) => Some(self.register_pair(Op::Abcd, 1, pair_mode(mode))),
            (5, 0) => Some(self.exchange(Mode::Dreg, Mode::Dreg)),
            (5, 1) => Some(self.exchange(Mode::Areg, Mode::Areg)),
            (6, 1) => Some(self.exchange(Mode::Dreg, Mode::Areg)),
            _ => self.register_to_ea(Op::And, size_of_field(g - 4), MEMORY_ALTERABLE),
        }
    }

    fn line_e(&mut self) -> Decoded {
        let word = self.word;
        let left = word & 0x0100 != 0;
        if word & 0x00C0 != 0x00C0 {
            let size = size_of_field((word >> 6) & 3);
            let op = shift_op((word >> 3) & 3, left);
            let source = if word & 0x0020 != 0 {
                EA::with_reg(Mode::Dreg, self.high_reg())
            } else {
                EA::imm(self.quick_count())
            };
            let destination = EA::with_reg(Mode::Dreg, self.reg() as u8);
            return Some(self.sized(op, size, Some(source), Some(destination)));
        }
        if word & 0x0800 != 0 {
            return None;
        }
        let op = shift_op((word >> 9) & 3, left);
        let destination = self.checked_ea(MEMORY_ALTERABLE, 2)?;
        Some(self.sized(op, 2, None, Some(destination)))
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
            _ => None,
        }
    }
}

pub fn decode(rom: &[u8], addr: i64) -> Insn {
    if addr < 0 || addr > rom.len() as i64 - 2 {
        return Insn::illegal(addr);
    }
    let start = addr as usize;
    let word = u16::from_be_bytes([rom[start], rom[start + 1]]);
    let mut decoder = Decoder {
        rom,
        addr,
        word,
        pos: addr + 2,
    };
    decoder.decode_line().unwrap_or_else(|| Insn::illegal(addr))
}
