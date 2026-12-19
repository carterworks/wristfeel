//! Z80 decoder: every documented instruction, and a clean refusal for the rest
//! (tools/z80/decode.py).
//!
//! Documented means the instruction set of the Zilog Z80 CPU User Manual plus
//! the documented DD/FD/ED/CB forms.  Encodings the manual does not list (SLL,
//! the IXH/IXL register forms, ED 70/71/77/7F, the DDCB register-destination
//! forms, prefixes a real Z80 would ignore) are refused, never guessed at.

use thiserror::Error;

use crate::pycompat::hex;

/// Why [`decode`] produced no instruction.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DecodeError {
    /// An encoding the decoder refuses (decode.py's `Unsupported`).
    #[error("unsupported opcode at {addr:04X}: {reason}")]
    Unsupported {
        /// Address of the instruction's first byte.
        addr: u16,
        /// What the encoding is, for example `"ED 70"`.
        reason: String,
    },
    /// The data ends inside the instruction (decode.py's `Short`).
    #[error("truncated instruction at {}", hex(i128::from(*addr), 4))]
    Short {
        /// The address of the missing byte; it may be 0x10000 or more.
        addr: i64,
    },
}

/// One decoded instruction, field for field decode.py's `Insn`.
///
/// The string fields hold decode.py's vocabulary (`op` such as `"ld16_mem"`,
/// operands such as `"(ix+d)"`) because the Python binding hands them to tools
/// that compare against those strings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Insn {
    /// Address of the first byte.
    pub addr: u16,
    /// Length in bytes, 1 to 4.
    pub length: u16,
    /// Operation, for example `"ld"`, `"jr"` or `"block"`.
    pub op: &'static str,
    /// Always empty; kept because decode.py's `Insn` has it.
    pub prefix: &'static str,
    /// Destination operand, the block instruction's name for `"block"`.
    pub dst: &'static str,
    /// Source operand.
    pub src: &'static str,
    /// Immediate byte or word, the opcode for `"block"`, the mode for `"im"`.
    pub imm: Option<u16>,
    /// Signed displacement, or the direction (+1/-1) of a block instruction.
    pub disp: Option<i16>,
    /// Condition, for example `"nz"`.
    pub cond: Option<&'static str>,
    /// Static transfer target.
    pub target: Option<u16>,
    /// Bit number of `bit`/`res`/`set`.
    pub bit: Option<u8>,
    /// T-states when not taken (or the only cost).
    pub cost: i64,
    /// T-states when a conditional transfer is taken.
    pub cost_taken: Option<i64>,
    /// T-states of a repeating block instruction that repeats.
    pub cost_repeat: Option<i64>,
    /// M1 cycles (refresh-register increments): 2 after a prefix, else 1.
    pub m1: u8,
    /// Disassembly, for example `"ld (ix-5),0x12"`.
    pub text: String,
}

impl Insn {
    /// The address after the instruction, wrapping at 0x10000.
    pub fn next_addr(&self) -> u16 {
        self.addr.wrapping_add(self.length)
    }

    /// How control leaves the instruction: `"jump"`, `"cond"`, `"call"`,
    /// `"condcall"`, `"ret"`, `"condret"`, `"rst"`, `"halt"` or `"next"`.
    pub fn flow(&self) -> &'static str {
        match self.op {
            "jp" if self.cond.is_none() => "jump",
            "jp" | "jr" | "djnz" => "cond",
            "call" if self.cond.is_none() => "call",
            "call" => "condcall",
            "ret" if self.cond.is_none() => "ret",
            "ret" => "condret",
            "reti" | "retn" => "ret",
            "rst" => "rst",
            "halt" => "halt",
            _ => "next",
        }
    }

    fn target_value(&self) -> u16 {
        self.target.unwrap_or_default()
    }

    fn imm_value(&self) -> u16 {
        self.imm.unwrap_or_default()
    }
}

/// Condition names by their 3-bit encoding.
pub const CONDITIONS: [&str; 8] = ["nz", "z", "nc", "c", "po", "pe", "p", "m"];
/// 8-bit operands by their 3-bit encoding (`"(hl)"` at 6).
pub const R8: [&str; 8] = ["b", "c", "d", "e", "h", "l", "(hl)", "a"];
/// Register pairs by their 2-bit encoding.
pub const RP: [&str; 4] = ["bc", "de", "hl", "sp"];
/// 8-bit arithmetic and logic operations by their 3-bit encoding.
pub const ALU: [&str; 8] = ["add", "adc", "sub", "sbc", "and", "xor", "or", "cp"];
/// CB-prefixed rotates and shifts by their 3-bit encoding (`None` is the
/// undocumented SLL).
pub const ROT: [Option<&str>; 8] = [
    Some("rlc"),
    Some("rrc"),
    Some("rl"),
    Some("rr"),
    Some("sla"),
    Some("sra"),
    None,
    Some("srl"),
];

/// decode.py's `BLOCK` table: for an ED-prefixed block opcode, its name,
/// whether it repeats, and its direction (+1 or -1); `None` for any other
/// opcode.
pub fn block(opcode: u8) -> Option<(&'static str, bool, i16)> {
    Some(match opcode {
        0xA0 => ("ldi", false, 1),
        0xA1 => ("cpi", false, 1),
        0xA2 => ("ini", false, 1),
        0xA3 => ("outi", false, 1),
        0xA8 => ("ldd", false, -1),
        0xA9 => ("cpd", false, -1),
        0xAA => ("ind", false, -1),
        0xAB => ("outd", false, -1),
        0xB0 => ("ldir", true, 1),
        0xB1 => ("cpir", true, 1),
        0xB2 => ("inir", true, 1),
        0xB3 => ("otir", true, 1),
        0xB8 => ("lddr", true, -1),
        0xB9 => ("cpdr", true, -1),
        0xBA => ("indr", true, -1),
        0xBB => ("otdr", true, -1),
        _ => return None,
    })
}

fn byte(data: &[u8], addr: i64, base: i64) -> Result<u8, DecodeError> {
    let offset = (addr.wrapping_sub(base) & 0xFFFF) as usize;
    data.get(offset).copied().ok_or(DecodeError::Short { addr })
}

fn word(data: &[u8], addr: i64, base: i64) -> Result<u16, DecodeError> {
    let low = byte(data, addr, base)? as u16;
    let high = byte(data, addr + 1, base)? as u16;
    Ok(low | (high << 8))
}

fn signed(value: u8) -> i16 {
    value as i8 as i16
}

fn operand(name: &str, insn: &Insn) -> String {
    if name == "(ix+d)" || name == "(iy+d)" {
        format!("({}{:+})", &name[1..3], insn.disp.unwrap_or(0))
    } else {
        name.to_string()
    }
}

fn text_of(insn: &Insn) -> String {
    let op = insn.op;
    let dst = operand(insn.dst, insn);
    let src = operand(insn.src, insn);
    let imm = insn.imm_value();
    let target = insn.target_value();
    match op {
        "block" => dst,
        "nop" | "halt" | "di" | "ei" | "exx" | "ex_af" | "daa" | "cpl" | "scf" | "ccf" | "neg"
        | "rrd" | "rld" | "reti" | "retn" => op.to_string(),
        "im" => format!("im {imm}"),
        "rlca" | "rrca" | "rla" | "rra" => op.to_string(),
        "ld" => {
            if src == "n" {
                format!("ld {dst},0x{imm:02X}")
            } else {
                format!("ld {dst},{src}")
            }
        }
        "ld16" => format!("ld {dst},0x{imm:04X}"),
        "ld16_mem" => {
            if dst == "(nn)" {
                format!("ld (0x{imm:04X}),{src}")
            } else {
                format!("ld {dst},(0x{imm:04X})")
            }
        }
        "ld_mem_a" => {
            if dst == "(nn)" {
                format!("ld (0x{imm:04X}),{src}")
            } else if src == "(nn)" {
                format!("ld {dst},(0x{imm:04X})")
            } else {
                format!("ld {dst},{src}")
            }
        }
        "ld_sp_hl" => format!("ld sp,{src}"),
        "ld_special" => format!("ld {dst},{src}"),
        "inc" | "dec" => format!("{op} {dst}"),
        "inc16" | "dec16" => format!("{} {dst}", &op[..op.len() - 2]),
        "add16" => format!("add {dst},{src}"),
        "add" | "adc" | "sbc" => {
            if src == "n" {
                format!("{op} a,0x{imm:02X}")
            } else {
                format!("{op} a,{src}")
            }
        }
        "sub" | "and" | "xor" | "or" | "cp" => {
            if src == "n" {
                format!("{op} 0x{imm:02X}")
            } else {
                format!("{op} {src}")
            }
        }
        "adc16" | "sbc16" => format!("{} hl,{src}", &op[..3]),
        "rlc" | "rrc" | "rl" | "rr" | "sla" | "sra" | "srl" => format!("{op} {dst}"),
        "bit" | "res" | "set" => format!("{op} {},{dst}", insn.bit.unwrap_or(0)),
        "jp" => {
            if let Some(cond) = insn.cond {
                format!("jp {cond},0x{target:04X}")
            } else if !dst.is_empty() {
                format!("jp {dst}")
            } else {
                format!("jp 0x{target:04X}")
            }
        }
        "jr" => {
            if let Some(cond) = insn.cond {
                format!("jr {cond},0x{target:04X}")
            } else {
                format!("jr 0x{target:04X}")
            }
        }
        "djnz" => format!("djnz 0x{target:04X}"),
        "call" => {
            if let Some(cond) = insn.cond {
                format!("call {cond},0x{target:04X}")
            } else {
                format!("call 0x{target:04X}")
            }
        }
        "ret" => match insn.cond {
            Some(cond) => format!("ret {cond}"),
            None => "ret".to_string(),
        },
        "rst" => format!("rst 0x{target:02X}"),
        "push" | "pop" => format!("{op} {dst}"),
        "ex" => format!("ex {dst},{src}"),
        "in" => {
            if src == "(n)" {
                format!("in a,(0x{imm:02X})")
            } else {
                format!("in {dst},(c)")
            }
        }
        "out" => {
            if dst == "(n)" {
                format!("out (0x{imm:02X}),a")
            } else {
                format!("out (c),{src}")
            }
        }
        _ => op.to_string(),
    }
}

fn base(addr: u16, length: u16, op: &'static str, cost: i64) -> Insn {
    Insn {
        addr,
        length,
        op,
        prefix: "",
        dst: "",
        src: "",
        imm: None,
        disp: None,
        cond: None,
        target: None,
        bit: None,
        cost,
        cost_taken: None,
        cost_repeat: None,
        m1: 1,
        text: String::new(),
    }
}

fn make(insn: Insn) -> Insn {
    let text = text_of(&insn);
    Insn { text, ..insn }
}

fn decode_main(data: &[u8], addr: u16, base_addr: i64) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let b = byte(data, at, base_addr)?;
    let rel_target = |disp: i16| ((at + 2 + disp as i64) & 0xFFFF) as u16;
    if b == 0x76 {
        return Ok(make(base(addr, 1, "halt", 4)));
    }
    if b < 0x40 {
        let kind = b & 7;
        if kind == 0 {
            if b == 0x00 {
                return Ok(make(base(addr, 1, "nop", 4)));
            }
            if b == 0x08 {
                return Ok(make(base(addr, 1, "ex_af", 4)));
            }
            let disp = signed(byte(data, at + 1, base_addr)?);
            let target = rel_target(disp);
            if b == 0x10 {
                return Ok(make(Insn {
                    disp: Some(disp),
                    target: Some(target),
                    cost_taken: Some(13),
                    ..base(addr, 2, "djnz", 8)
                }));
            }
            if b == 0x18 {
                return Ok(make(Insn {
                    disp: Some(disp),
                    target: Some(target),
                    ..base(addr, 2, "jr", 12)
                }));
            }
            return Ok(make(Insn {
                cond: Some(CONDITIONS[((b >> 3) & 3) as usize]),
                disp: Some(disp),
                target: Some(target),
                cost_taken: Some(12),
                ..base(addr, 2, "jr", 7)
            }));
        }
        if kind == 1 {
            let reg = RP[((b >> 4) & 3) as usize];
            if b & 0x0F == 0x01 {
                return Ok(make(Insn {
                    dst: reg,
                    imm: Some(word(data, at + 1, base_addr)?),
                    ..base(addr, 3, "ld16", 10)
                }));
            }
            return Ok(make(Insn {
                dst: "hl",
                src: reg,
                ..base(addr, 1, "add16", 11)
            }));
        }
        if kind == 2 {
            let simple = |dst, src| {
                Ok(make(Insn {
                    dst,
                    src,
                    ..base(addr, 1, "ld_mem_a", 7)
                }))
            };
            match b {
                0x02 => return simple("(bc)", "a"),
                0x12 => return simple("(de)", "a"),
                0x0A => return simple("a", "(bc)"),
                0x1A => return simple("a", "(de)"),
                _ => {}
            }
            let imm = Some(word(data, at + 1, base_addr)?);
            return Ok(make(match b {
                0x22 => Insn {
                    dst: "(nn)",
                    src: "hl",
                    imm,
                    ..base(addr, 3, "ld16_mem", 16)
                },
                0x32 => Insn {
                    dst: "(nn)",
                    src: "a",
                    imm,
                    ..base(addr, 3, "ld_mem_a", 13)
                },
                0x2A => Insn {
                    dst: "hl",
                    src: "(nn)",
                    imm,
                    ..base(addr, 3, "ld16_mem", 16)
                },
                _ => Insn {
                    dst: "a",
                    src: "(nn)",
                    imm,
                    ..base(addr, 3, "ld_mem_a", 13)
                },
            }));
        }
        if kind == 3 {
            let reg = RP[((b >> 4) & 3) as usize];
            let op = if b & 0x0F == 0x03 { "inc16" } else { "dec16" };
            return Ok(make(Insn {
                dst: reg,
                ..base(addr, 1, op, 6)
            }));
        }
        if kind == 4 || kind == 5 {
            let reg = R8[((b >> 3) & 7) as usize];
            let op = if kind == 4 { "inc" } else { "dec" };
            let cost = if reg == "(hl)" { 11 } else { 4 };
            return Ok(make(Insn {
                dst: reg,
                ..base(addr, 1, op, cost)
            }));
        }
        if kind == 6 {
            let reg = R8[((b >> 3) & 7) as usize];
            let cost = if reg == "(hl)" { 10 } else { 7 };
            return Ok(make(Insn {
                dst: reg,
                src: "n",
                imm: Some(byte(data, at + 1, base_addr)? as u16),
                ..base(addr, 2, "ld", cost)
            }));
        }
        let op =
            ["rlca", "rrca", "rla", "rra", "daa", "cpl", "scf", "ccf"][((b >> 3) & 7) as usize];
        return Ok(make(base(addr, 1, op, 4)));
    }
    if b < 0x80 {
        let dst = R8[((b >> 3) & 7) as usize];
        let src = R8[(b & 7) as usize];
        let cost = if dst == "(hl)" || src == "(hl)" { 7 } else { 4 };
        return Ok(make(Insn {
            dst,
            src,
            ..base(addr, 1, "ld", cost)
        }));
    }
    if b < 0xC0 {
        let reg = R8[(b & 7) as usize];
        let cost = if reg == "(hl)" { 7 } else { 4 };
        return Ok(make(Insn {
            dst: "a",
            src: reg,
            ..base(addr, 1, ALU[((b >> 3) & 7) as usize], cost)
        }));
    }
    match b {
        0xC3 | 0xCD => {
            let target = word(data, at + 1, base_addr)?;
            let (op, cost) = if b == 0xC3 { ("jp", 10) } else { ("call", 17) };
            return Ok(make(Insn {
                target: Some(target),
                imm: Some(target),
                ..base(addr, 3, op, cost)
            }));
        }
        0xC9 => return Ok(make(base(addr, 1, "ret", 10))),
        0xD3 => {
            return Ok(make(Insn {
                dst: "(n)",
                src: "a",
                imm: Some(byte(data, at + 1, base_addr)? as u16),
                ..base(addr, 2, "out", 11)
            }));
        }
        0xD9 => return Ok(make(base(addr, 1, "exx", 4))),
        0xDB => {
            return Ok(make(Insn {
                dst: "a",
                src: "(n)",
                imm: Some(byte(data, at + 1, base_addr)? as u16),
                ..base(addr, 2, "in", 11)
            }));
        }
        0xE3 => {
            return Ok(make(Insn {
                dst: "(sp)",
                src: "hl",
                ..base(addr, 1, "ex", 19)
            }));
        }
        0xE9 => {
            return Ok(make(Insn {
                dst: "(hl)",
                ..base(addr, 1, "jp", 4)
            }));
        }
        0xEB => {
            return Ok(make(Insn {
                dst: "de",
                src: "hl",
                ..base(addr, 1, "ex", 4)
            }));
        }
        0xF3 => return Ok(make(base(addr, 1, "di", 4))),
        0xF9 => {
            return Ok(make(Insn {
                dst: "sp",
                src: "hl",
                ..base(addr, 1, "ld_sp_hl", 6)
            }));
        }
        0xFB => return Ok(make(base(addr, 1, "ei", 4))),
        0xCB => return decode_cb(data, addr, base_addr),
        0xDD => return decode_indexed(data, addr, base_addr, "ix"),
        0xED => return decode_ed(data, addr, base_addr),
        0xFD => return decode_indexed(data, addr, base_addr, "iy"),
        _ => {}
    }
    let cond = CONDITIONS[((b >> 3) & 7) as usize];
    let stack_pair = ["bc", "de", "hl", "af"][((b >> 4) & 3) as usize];
    match b & 7 {
        0 => Ok(make(Insn {
            cond: Some(cond),
            cost_taken: Some(11),
            ..base(addr, 1, "ret", 5)
        })),
        1 => Ok(make(Insn {
            dst: stack_pair,
            ..base(addr, 1, "pop", 10)
        })),
        2 => {
            let target = word(data, at + 1, base_addr)?;
            Ok(make(Insn {
                cond: Some(cond),
                target: Some(target),
                imm: Some(target),
                ..base(addr, 3, "jp", 10)
            }))
        }
        4 => {
            let target = word(data, at + 1, base_addr)?;
            Ok(make(Insn {
                cond: Some(cond),
                target: Some(target),
                imm: Some(target),
                cost_taken: Some(17),
                ..base(addr, 3, "call", 10)
            }))
        }
        5 => Ok(make(Insn {
            dst: stack_pair,
            ..base(addr, 1, "push", 11)
        })),
        6 => Ok(make(Insn {
            dst: "a",
            src: "n",
            imm: Some(byte(data, at + 1, base_addr)? as u16),
            ..base(addr, 2, ALU[((b >> 3) & 7) as usize], 7)
        })),
        7 => Ok(make(Insn {
            target: Some((b & 0x38) as u16),
            ..base(addr, 1, "rst", 11)
        })),
        _ => unreachable!("unhandled main opcode {b:02X}"),
    }
}

fn decode_cb(data: &[u8], addr: u16, base_addr: i64) -> Result<Insn, DecodeError> {
    let opcode = byte(data, addr as i64 + 1, base_addr)?;
    let reg = R8[(opcode & 7) as usize];
    let bit = (opcode >> 3) & 7;
    let group = opcode >> 6;
    let cost = if reg == "(hl)" { 15 } else { 8 };
    match group {
        0 => match ROT[bit as usize] {
            None => Err(DecodeError::Unsupported {
                addr,
                reason: "CB SLL (undocumented)".to_string(),
            }),
            Some(name) => Ok(make(Insn {
                dst: reg,
                ..base(addr, 2, name, cost)
            })),
        },
        1 => Ok(make(Insn {
            dst: reg,
            bit: Some(bit),
            ..base(addr, 2, "bit", if reg == "(hl)" { 12 } else { 8 })
        })),
        2 => Ok(make(Insn {
            dst: reg,
            bit: Some(bit),
            ..base(addr, 2, "res", cost)
        })),
        _ => Ok(make(Insn {
            dst: reg,
            bit: Some(bit),
            ..base(addr, 2, "set", cost)
        })),
    }
}

fn decode_ed(data: &[u8], addr: u16, base_addr: i64) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let opcode = byte(data, at + 1, base_addr)?;
    if let Some((name, repeat, direction)) = block(opcode) {
        return Ok(make(Insn {
            dst: name,
            imm: Some(opcode as u16),
            disp: Some(direction),
            cost_repeat: if repeat { Some(21) } else { None },
            ..base(addr, 2, "block", 16)
        }));
    }
    let pair = RP[((opcode >> 4) & 3) as usize];
    let reg = R8[((opcode >> 3) & 7) as usize];
    Ok(make(match opcode {
        0x4D => base(addr, 2, "reti", 14),
        0x45 | 0x55 | 0x5D | 0x65 | 0x6D | 0x75 | 0x7D => base(addr, 2, "retn", 14),
        0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 | 0x78 => Insn {
            dst: reg,
            src: "(c)",
            ..base(addr, 2, "in", 12)
        },
        0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x79 => Insn {
            dst: "(c)",
            src: reg,
            ..base(addr, 2, "out", 12)
        },
        0x42 | 0x52 | 0x62 | 0x72 => Insn {
            dst: "hl",
            src: pair,
            ..base(addr, 2, "sbc16", 15)
        },
        0x4A | 0x5A | 0x6A | 0x7A => Insn {
            dst: "hl",
            src: pair,
            ..base(addr, 2, "adc16", 15)
        },
        0x4B | 0x5B | 0x6B | 0x7B => Insn {
            dst: pair,
            src: "(nn)",
            imm: Some(word(data, at + 2, base_addr)?),
            ..base(addr, 4, "ld16_mem", 20)
        },
        0x43 | 0x53 | 0x63 | 0x73 => Insn {
            dst: "(nn)",
            src: pair,
            imm: Some(word(data, at + 2, base_addr)?),
            ..base(addr, 4, "ld16_mem", 20)
        },
        0x44 | 0x4C | 0x54 | 0x5C | 0x64 | 0x6C | 0x74 | 0x7C => base(addr, 2, "neg", 8),
        0x46 | 0x4E | 0x66 | 0x6E => Insn {
            imm: Some(0),
            ..base(addr, 2, "im", 8)
        },
        0x56 | 0x76 => Insn {
            imm: Some(1),
            ..base(addr, 2, "im", 8)
        },
        0x5E | 0x7E => Insn {
            imm: Some(2),
            ..base(addr, 2, "im", 8)
        },
        0x47 => Insn {
            dst: "i",
            src: "a",
            ..base(addr, 2, "ld_special", 9)
        },
        0x4F => Insn {
            dst: "r",
            src: "a",
            ..base(addr, 2, "ld_special", 9)
        },
        0x57 => Insn {
            dst: "a",
            src: "i",
            ..base(addr, 2, "ld_special", 9)
        },
        0x5F => Insn {
            dst: "a",
            src: "r",
            ..base(addr, 2, "ld_special", 9)
        },
        0x67 => base(addr, 2, "rrd", 18),
        0x6F => base(addr, 2, "rld", 18),
        _ => {
            return Err(DecodeError::Unsupported {
                addr,
                reason: format!("ED {opcode:02X}"),
            });
        }
    }))
}

enum IndexedKind {
    Add16(Option<&'static str>),
    Ld16,
    Ld16MemOut,
    Inc16,
    Ld16MemIn,
    Dec16,
    IncMem,
    DecMem,
    LdMemN,
    LdRMem(&'static str),
    LdMemR(&'static str),
    AluMem(&'static str),
    Pop,
    ExSp,
    Push,
    JpReg,
    LdSpReg,
}

fn indexed_entry(opcode: u8) -> Option<(IndexedKind, u16, i64)> {
    use IndexedKind::*;
    Some(match opcode {
        0x09 => (Add16(Some("bc")), 2, 15),
        0x19 => (Add16(Some("de")), 2, 15),
        0x29 => (Add16(None), 2, 15),
        0x39 => (Add16(Some("sp")), 2, 15),
        0x21 => (Ld16, 4, 14),
        0x22 => (Ld16MemOut, 4, 20),
        0x23 => (Inc16, 2, 10),
        0x2A => (Ld16MemIn, 4, 20),
        0x2B => (Dec16, 2, 10),
        0x34 => (IncMem, 3, 23),
        0x35 => (DecMem, 3, 23),
        0x36 => (LdMemN, 4, 19),
        0x46 => (LdRMem("b"), 3, 19),
        0x4E => (LdRMem("c"), 3, 19),
        0x56 => (LdRMem("d"), 3, 19),
        0x5E => (LdRMem("e"), 3, 19),
        0x66 => (LdRMem("h"), 3, 19),
        0x6E => (LdRMem("l"), 3, 19),
        0x7E => (LdRMem("a"), 3, 19),
        0x70 => (LdMemR("b"), 3, 19),
        0x71 => (LdMemR("c"), 3, 19),
        0x72 => (LdMemR("d"), 3, 19),
        0x73 => (LdMemR("e"), 3, 19),
        0x74 => (LdMemR("h"), 3, 19),
        0x75 => (LdMemR("l"), 3, 19),
        0x77 => (LdMemR("a"), 3, 19),
        0x86 => (AluMem("add"), 3, 19),
        0x8E => (AluMem("adc"), 3, 19),
        0x96 => (AluMem("sub"), 3, 19),
        0x9E => (AluMem("sbc"), 3, 19),
        0xA6 => (AluMem("and"), 3, 19),
        0xAE => (AluMem("xor"), 3, 19),
        0xB6 => (AluMem("or"), 3, 19),
        0xBE => (AluMem("cp"), 3, 19),
        0xE1 => (Pop, 2, 14),
        0xE3 => (ExSp, 2, 23),
        0xE5 => (Push, 2, 15),
        0xE9 => (JpReg, 2, 8),
        0xF9 => (LdSpReg, 2, 10),
        _ => return None,
    })
}

fn decode_indexed(
    data: &[u8],
    addr: u16,
    base_addr: i64,
    reg: &'static str,
) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let opcode = byte(data, at + 1, base_addr)?;
    if opcode == 0xCB {
        return decode_indexed_cb(data, addr, base_addr, reg);
    }
    if matches!(opcode, 0xDD | 0xED | 0xFD) {
        return Err(DecodeError::Unsupported {
            addr,
            reason: format!("{reg} prefix before another prefix"),
        });
    }
    let Some((kind, length, cost)) = indexed_entry(opcode) else {
        return Err(DecodeError::Unsupported {
            addr,
            reason: format!("{reg} {opcode:02X}"),
        });
    };
    let (mem, jp_reg) = if reg == "ix" {
        ("(ix+d)", "(ix)")
    } else {
        ("(iy+d)", "(iy)")
    };
    let plain = |op| base(addr, length, op, cost);
    use IndexedKind::*;
    let insn = match kind {
        Add16(src) => Insn {
            dst: reg,
            src: src.unwrap_or(reg),
            ..plain("add16")
        },
        Ld16 => Insn {
            dst: reg,
            imm: Some(word(data, at + 2, base_addr)?),
            ..plain("ld16")
        },
        Ld16MemOut => Insn {
            dst: "(nn)",
            src: reg,
            imm: Some(word(data, at + 2, base_addr)?),
            ..plain("ld16_mem")
        },
        Ld16MemIn => Insn {
            dst: reg,
            src: "(nn)",
            imm: Some(word(data, at + 2, base_addr)?),
            ..plain("ld16_mem")
        },
        Inc16 => Insn {
            dst: reg,
            ..plain("inc16")
        },
        Dec16 => Insn {
            dst: reg,
            ..plain("dec16")
        },
        Pop => Insn {
            dst: reg,
            ..plain("pop")
        },
        Push => Insn {
            dst: reg,
            ..plain("push")
        },
        ExSp => Insn {
            dst: "(sp)",
            src: reg,
            ..plain("ex")
        },
        JpReg => Insn {
            dst: jp_reg,
            ..plain("jp")
        },
        LdSpReg => Insn {
            dst: "sp",
            src: reg,
            ..plain("ld_sp_hl")
        },
        IncMem | DecMem | LdMemN | LdRMem(_) | LdMemR(_) | AluMem(_) => {
            let disp = Some(signed(byte(data, at + 2, base_addr)?));
            match kind {
                IncMem => Insn {
                    dst: mem,
                    disp,
                    ..plain("inc")
                },
                DecMem => Insn {
                    dst: mem,
                    disp,
                    ..plain("dec")
                },
                LdMemN => Insn {
                    dst: mem,
                    src: "n",
                    disp,
                    imm: Some(byte(data, at + 3, base_addr)? as u16),
                    ..plain("ld")
                },
                LdRMem(dst) => Insn {
                    dst,
                    src: mem,
                    disp,
                    ..plain("ld")
                },
                LdMemR(src) => Insn {
                    dst: mem,
                    src,
                    disp,
                    ..plain("ld")
                },
                AluMem(op) => Insn {
                    dst: "a",
                    src: mem,
                    disp,
                    ..plain(op)
                },
                _ => unreachable!(),
            }
        }
    };
    Ok(make(insn))
}

fn decode_indexed_cb(
    data: &[u8],
    addr: u16,
    base_addr: i64,
    reg: &'static str,
) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let disp = Some(signed(byte(data, at + 2, base_addr)?));
    let opcode = byte(data, at + 3, base_addr)?;
    if opcode & 7 != 6 {
        return Err(DecodeError::Unsupported {
            addr,
            reason: format!("{reg} CB with register destination (undocumented)"),
        });
    }
    let bit = (opcode >> 3) & 7;
    let mem = if reg == "ix" { "(ix+d)" } else { "(iy+d)" };
    let insn = match opcode >> 6 {
        0 => match ROT[bit as usize] {
            None => {
                return Err(DecodeError::Unsupported {
                    addr,
                    reason: format!("{reg} CB SLL (undocumented)"),
                });
            }
            Some(name) => Insn {
                dst: mem,
                disp,
                ..base(addr, 4, name, 23)
            },
        },
        1 => Insn {
            dst: mem,
            bit: Some(bit),
            disp,
            ..base(addr, 4, "bit", 20)
        },
        2 => Insn {
            dst: mem,
            bit: Some(bit),
            disp,
            ..base(addr, 4, "res", 23)
        },
        _ => Insn {
            dst: mem,
            bit: Some(bit),
            disp,
            ..base(addr, 4, "set", 23)
        },
    };
    Ok(make(insn))
}

/// Decodes the instruction at `addr`, where `data[0]` is address `base`;
/// addresses wrap at 0x10000 as decode.py's do.
///
/// # Errors
///
/// [`DecodeError::Unsupported`] for an undocumented encoding,
/// [`DecodeError::Short`] when `data` ends inside the instruction.
///
/// # Example
///
/// ```
/// let insn = z80::decode(&[0xDD, 0x36, 0xFB, 0x12], 0, 0).unwrap();
/// assert_eq!(insn.text, "ld (ix-5),0x12");
/// assert_eq!(insn.next_addr(), 4);
/// ```
pub fn decode(data: &[u8], addr: i64, base: i64) -> Result<Insn, DecodeError> {
    let addr = (addr & 0xFFFF) as u16;
    let insn = decode_main(data, addr, base)?;
    if matches!(byte(data, addr as i64, base)?, 0xCB | 0xDD | 0xED | 0xFD) {
        return Ok(Insn { m1: 2, ..insn });
    }
    Ok(insn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> String {
        let mut data = bytes.to_vec();
        data.extend_from_slice(&[0; 4]);
        decode(&data, 0, 0).unwrap().text
    }

    #[test]
    fn texts_match_the_python_decoder() {
        assert_eq!(text(&[0xDD, 0x36, 0xFB, 0x12]), "ld (ix-5),0x12");
        assert_eq!(text(&[0xFD, 0xCB, 0x00, 0x46]), "bit 0,(iy+0)");
        assert_eq!(text(&[0x18, 0xFE]), "jr 0x0000");
        assert_eq!(text(&[0xED, 0xB0]), "ldir");
        assert_eq!(text(&[0xED, 0x7B, 0x34, 0x12]), "ld sp,(0x1234)");
        assert_eq!(text(&[0xFF]), "rst 0x38");
        assert_eq!(text(&[0xE8]), "ret pe");
    }

    #[test]
    fn refusals_and_truncation() {
        assert_eq!(
            decode(&[0xCB, 0x30], 0, 0).unwrap_err().to_string(),
            "unsupported opcode at 0000: CB SLL (undocumented)"
        );
        assert_eq!(
            decode(&[0xDD], 0x1000, 0x1000).unwrap_err().to_string(),
            "truncated instruction at 1001"
        );
        assert_eq!(decode(&[0xDD, 0xE9], 0, 0).unwrap().m1, 2);
    }

    #[test]
    fn next_addr_wraps_and_flow_classifies() {
        let at = |bytes: &[u8], addr: i64| decode(bytes, addr, addr).unwrap();
        assert_eq!(at(&[0xC3, 0, 0], 0xFFFE).next_addr(), 1);
        let flows: Vec<&str> = [
            &[0xC3, 0, 0][..],
            &[0xC2, 0, 0],
            &[0x10, 0],
            &[0xCD, 0, 0],
            &[0xC4, 0, 0],
            &[0xC9],
            &[0xC0],
            &[0xED, 0x4D],
            &[0xFF],
            &[0x76],
            &[0x00],
        ]
        .iter()
        .map(|bytes| at(bytes, 0).flow())
        .collect();
        assert_eq!(
            flows,
            [
                "jump", "cond", "cond", "call", "condcall", "ret", "condret", "ret", "rst", "halt",
                "next"
            ]
        );
    }

    #[test]
    fn block_table() {
        assert_eq!(block(0xB0), Some(("ldir", true, 1)));
        assert_eq!(block(0xAB), Some(("outd", false, -1)));
        assert_eq!(block(0xA4), None);
    }
}
