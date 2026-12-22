use crate::text::hex;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DecodeError {
    #[error("unsupported opcode at {addr:04X}: {reason}")]
    Unsupported { addr: u16, reason: String },
    #[error("truncated instruction at {}", hex(*addr, 4))]
    Short { addr: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Insn {
    pub addr: u16,
    pub length: u16,
    pub op: &'static str,
    pub prefix: &'static str,
    pub dst: &'static str,
    pub src: &'static str,
    pub imm: Option<u16>,
    pub disp: Option<i16>,
    pub cond: Option<&'static str>,
    pub target: Option<u16>,
    pub bit: Option<u8>,
    pub cost: i64,
    pub cost_taken: Option<i64>,
    pub cost_repeat: Option<i64>,
    pub m1: u8,
}

impl Insn {
    pub fn next_addr(&self) -> u16 {
        self.addr.wrapping_add(self.length)
    }
}

pub const CONDITIONS: [&str; 8] = ["nz", "z", "nc", "c", "po", "pe", "p", "m"];
pub const R8: [&str; 8] = ["b", "c", "d", "e", "h", "l", "(hl)", "a"];
pub const RP: [&str; 4] = ["bc", "de", "hl", "sp"];
pub const ALU: [&str; 8] = ["add", "adc", "sub", "sbc", "and", "xor", "or", "cp"];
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
    }
}

/// An instruction the game's sound driver never uses.
fn unsupported(addr: u16, opcode: impl std::fmt::Display) -> DecodeError {
    DecodeError::Unsupported {
        addr,
        reason: opcode.to_string(),
    }
}

fn decode_main(data: &[u8], addr: u16, base_addr: i64) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let b = byte(data, at, base_addr)?;
    if b == 0x76 {
        return Err(unsupported(addr, "halt"));
    }
    if b < 0x40 {
        return decode_low(data, addr, base_addr, b);
    }
    if b < 0x80 {
        let dst = R8[((b >> 3) & 7) as usize];
        let src = R8[(b & 7) as usize];
        let cost = if dst == "(hl)" || src == "(hl)" { 7 } else { 4 };
        return Ok(Insn {
            dst,
            src,
            ..base(addr, 1, "ld", cost)
        });
    }
    if b < 0xC0 {
        let reg = R8[(b & 7) as usize];
        let cost = if reg == "(hl)" { 7 } else { 4 };
        return Ok(Insn {
            dst: "a",
            src: reg,
            ..base(addr, 1, ALU[((b >> 3) & 7) as usize], cost)
        });
    }
    decode_high(data, addr, base_addr, b)
}

/// Opcodes 00 to 3F: relative jumps, 16-bit loads and arithmetic, increments, rotates of A.
fn decode_low(data: &[u8], addr: u16, base_addr: i64, b: u8) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let pair = RP[((b >> 4) & 3) as usize];
    let reg = R8[((b >> 3) & 7) as usize];
    let in_memory = reg == "(hl)";
    let plain = |op, dst, src, cost| Insn {
        dst,
        src,
        ..base(addr, 1, op, cost)
    };
    let with_word = |op, dst, src, cost| {
        Ok(Insn {
            imm: Some(word(data, at + 1, base_addr)?),
            length: 3,
            ..plain(op, dst, src, cost)
        })
    };
    let relative = |op, cost, cost_taken, cond| {
        let disp = signed(byte(data, at + 1, base_addr)?);
        Ok(Insn {
            disp: Some(disp),
            target: Some(((at + 2 + disp as i64) & 0xFFFF) as u16),
            cost_taken,
            cond,
            ..base(addr, 2, op, cost)
        })
    };
    Ok(match b {
        0x08 => base(addr, 1, "ex_af", 4),
        0x18 => relative("jr", 12, None, None)?,
        0x20 | 0x28 | 0x30 | 0x38 => {
            let cond = CONDITIONS[((b >> 3) & 3) as usize];
            relative("jr", 7, Some(12), Some(cond))?
        }
        0x01 | 0x11 | 0x21 | 0x31 => with_word("ld16", pair, "", 10)?,
        0x09 | 0x19 | 0x29 | 0x39 => plain("add16", "hl", pair, 11),
        0x0A => plain("ld_mem_a", "a", "(bc)", 7),
        0x1A => plain("ld_mem_a", "a", "(de)", 7),
        0x00 | 0x02 | 0x10 | 0x12 | 0x22 | 0x2A => {
            return Err(unsupported(addr, format_args!("{b:02X}")));
        }
        0x32 => with_word("ld_mem_a", "(nn)", "a", 13)?,
        0x3A => with_word("ld_mem_a", "a", "(nn)", 13)?,
        _ => match b & 7 {
            3 if b & 8 == 0 => plain("inc16", pair, "", 6),
            3 => plain("dec16", pair, "", 6),
            4 => plain("inc", reg, "", if in_memory { 11 } else { 4 }),
            5 => plain("dec", reg, "", if in_memory { 11 } else { 4 }),
            6 => Insn {
                length: 2,
                imm: Some(byte(data, at + 1, base_addr)? as u16),
                ..plain("ld", reg, "n", if in_memory { 10 } else { 7 })
            },
            _ => {
                let ops = ["rlca", "rrca", "rla", "rra", "daa", "cpl", "scf", "ccf"];
                base(addr, 1, ops[((b >> 3) & 7) as usize], 4)
            }
        },
    })
}

/// Opcodes C0 to FF: returns, jumps, calls, the stack, immediates and the prefixes.
fn decode_high(data: &[u8], addr: u16, base_addr: i64, b: u8) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let cond = Some(CONDITIONS[((b >> 3) & 7) as usize]);
    let plain = |op, dst, src, cost| Insn {
        dst,
        src,
        ..base(addr, 1, op, cost)
    };
    let with_byte = |op, dst, src, cost| {
        Ok(Insn {
            imm: Some(byte(data, at + 1, base_addr)? as u16),
            length: 2,
            ..plain(op, dst, src, cost)
        })
    };
    let to_target = |op, cost, cost_taken, cond| {
        let target = Some(word(data, at + 1, base_addr)?);
        Ok(Insn {
            target,
            imm: target,
            cost_taken,
            cond,
            ..base(addr, 3, op, cost)
        })
    };
    Ok(match b {
        0xCB => return decode_cb(data, addr, base_addr),
        0xDD => return decode_indexed(data, addr, base_addr, "ix"),
        0xED => return decode_ed(data, addr, base_addr),
        0xFD => return decode_indexed(data, addr, base_addr, "iy"),
        0xC3 => to_target("jp", 10, None, None)?,
        0xCD => to_target("call", 17, None, None)?,
        0xC9 => base(addr, 1, "ret", 10),
        0xD9 => base(addr, 1, "exx", 4),
        0xF3 => base(addr, 1, "di", 4),
        0xD3 | 0xDB | 0xE3 | 0xE9 | 0xEB | 0xF9 | 0xFB => {
            return Err(unsupported(addr, format_args!("{b:02X}")));
        }
        _ => match b & 7 {
            0 => Insn {
                cond,
                cost_taken: Some(11),
                ..base(addr, 1, "ret", 5)
            },
            2 => to_target("jp", 10, None, cond)?,
            6 => with_byte(ALU[((b >> 3) & 7) as usize], "a", "n", 7)?,
            _ => return Err(unsupported(addr, format_args!("{b:02X}"))),
        },
    })
}

fn decode_cb(data: &[u8], addr: u16, base_addr: i64) -> Result<Insn, DecodeError> {
    let opcode = byte(data, addr as i64 + 1, base_addr)?;
    let reg = R8[(opcode & 7) as usize];
    let bit = (opcode >> 3) & 7;
    let cost = if reg == "(hl)" { 15 } else { 8 };
    match (opcode >> 6, ROT[bit as usize]) {
        (0, Some(name)) => Ok(Insn {
            dst: reg,
            ..base(addr, 2, name, cost)
        }),
        (1, _) => Ok(Insn {
            dst: reg,
            bit: Some(bit),
            ..base(addr, 2, "bit", if reg == "(hl)" { 12 } else { 8 })
        }),
        _ => Err(unsupported(addr, format_args!("CB {opcode:02X}"))),
    }
}

fn decode_ed(data: &[u8], addr: u16, base_addr: i64) -> Result<Insn, DecodeError> {
    match byte(data, addr as i64 + 1, base_addr)? {
        0xB0 => Ok(Insn {
            cost_repeat: Some(21),
            ..base(addr, 2, "ldir", 16)
        }),
        opcode => Err(unsupported(addr, format_args!("ED {opcode:02X}"))),
    }
}

fn decode_indexed(
    data: &[u8],
    addr: u16,
    base_addr: i64,
    reg: &'static str,
) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let opcode = byte(data, at + 1, base_addr)?;
    let mem = if reg == "ix" { "(ix+d)" } else { "(iy+d)" };
    let on_reg = |op, cost| Insn {
        dst: reg,
        ..base(addr, 2, op, cost)
    };
    let with_word = |op, cost| {
        Ok(Insn {
            imm: Some(word(data, at + 2, base_addr)?),
            ..base(addr, 4, op, cost)
        })
    };
    let on_mem = |op, cost| {
        Ok(Insn {
            dst: mem,
            disp: Some(signed(byte(data, at + 2, base_addr)?)),
            ..base(addr, 3, op, cost)
        })
    };
    Ok(match opcode {
        0x09 | 0x19 | 0x39 => Insn {
            src: RP[((opcode >> 4) & 3) as usize],
            ..on_reg("add16", 15)
        },
        0x21 => Insn {
            dst: reg,
            ..with_word("ld16", 14)?
        },
        0x34 => on_mem("inc", 23)?,
        0x36 => Insn {
            length: 4,
            src: "n",
            imm: Some(byte(data, at + 3, base_addr)? as u16),
            ..on_mem("ld", 19)?
        },
        0x46 | 0x4E | 0x56 | 0x5E | 0x66 | 0x6E | 0x7E => Insn {
            dst: R8[((opcode >> 3) & 7) as usize],
            src: mem,
            ..on_mem("ld", 19)?
        },
        0x70..=0x75 | 0x77 => Insn {
            src: R8[(opcode & 7) as usize],
            ..on_mem("ld", 19)?
        },
        0x86 | 0x8E | 0x96 | 0x9E | 0xA6 | 0xAE | 0xB6 | 0xBE => Insn {
            dst: "a",
            src: mem,
            ..on_mem(ALU[((opcode >> 3) & 7) as usize], 19)?
        },
        _ => return Err(unsupported(addr, format_args!("{reg} {opcode:02X}"))),
    })
}

pub fn decode(data: &[u8], addr: i64, base: i64) -> Result<Insn, DecodeError> {
    let addr = (addr & 0xFFFF) as u16;
    let insn = decode_main(data, addr, base)?;
    if matches!(byte(data, addr as i64, base)?, 0xCB | 0xDD | 0xED | 0xFD) {
        return Ok(Insn { m1: 2, ..insn });
    }
    Ok(insn)
}
