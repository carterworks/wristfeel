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

fn decode_main(data: &[u8], addr: u16, base_addr: i64) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let b = byte(data, at, base_addr)?;
    if b == 0x76 {
        return Ok(base(addr, 1, "halt", 4));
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
        0x00 => base(addr, 1, "nop", 4),
        0x08 => base(addr, 1, "ex_af", 4),
        0x10 => relative("djnz", 8, Some(13), None)?,
        0x18 => relative("jr", 12, None, None)?,
        0x20 | 0x28 | 0x30 | 0x38 => {
            let cond = CONDITIONS[((b >> 3) & 3) as usize];
            relative("jr", 7, Some(12), Some(cond))?
        }
        0x01 | 0x11 | 0x21 | 0x31 => with_word("ld16", pair, "", 10)?,
        0x09 | 0x19 | 0x29 | 0x39 => plain("add16", "hl", pair, 11),
        0x02 => plain("ld_mem_a", "(bc)", "a", 7),
        0x12 => plain("ld_mem_a", "(de)", "a", 7),
        0x0A => plain("ld_mem_a", "a", "(bc)", 7),
        0x1A => plain("ld_mem_a", "a", "(de)", 7),
        0x22 => with_word("ld16_mem", "(nn)", "hl", 16)?,
        0x2A => with_word("ld16_mem", "hl", "(nn)", 16)?,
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
    let stack_pair = ["bc", "de", "hl", "af"][((b >> 4) & 3) as usize];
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
        0xD3 => with_byte("out", "(n)", "a", 11)?,
        0xDB => with_byte("in", "a", "(n)", 11)?,
        0xD9 => base(addr, 1, "exx", 4),
        0xE3 => plain("ex", "(sp)", "hl", 19),
        0xEB => plain("ex", "de", "hl", 4),
        0xE9 => plain("jp", "(hl)", "", 4),
        0xF9 => plain("ld_sp_hl", "sp", "hl", 6),
        0xF3 => base(addr, 1, "di", 4),
        0xFB => base(addr, 1, "ei", 4),
        _ => match b & 7 {
            0 => Insn {
                cond,
                cost_taken: Some(11),
                ..base(addr, 1, "ret", 5)
            },
            1 => plain("pop", stack_pair, "", 10),
            2 => to_target("jp", 10, None, cond)?,
            4 => to_target("call", 10, Some(17), cond)?,
            5 => plain("push", stack_pair, "", 11),
            6 => with_byte(ALU[((b >> 3) & 7) as usize], "a", "n", 7)?,
            7 => Insn {
                target: Some((b & 0x38) as u16),
                ..base(addr, 1, "rst", 11)
            },
            _ => unreachable!("unhandled main opcode {b:02X}"),
        },
    })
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
            Some(name) => Ok(Insn {
                dst: reg,
                ..base(addr, 2, name, cost)
            }),
        },
        1 => Ok(Insn {
            dst: reg,
            bit: Some(bit),
            ..base(addr, 2, "bit", if reg == "(hl)" { 12 } else { 8 })
        }),
        2 => Ok(Insn {
            dst: reg,
            bit: Some(bit),
            ..base(addr, 2, "res", cost)
        }),
        _ => Ok(Insn {
            dst: reg,
            bit: Some(bit),
            ..base(addr, 2, "set", cost)
        }),
    }
}

fn decode_ed(data: &[u8], addr: u16, base_addr: i64) -> Result<Insn, DecodeError> {
    let at = addr as i64;
    let opcode = byte(data, at + 1, base_addr)?;
    if let Some((name, repeat, direction)) = block(opcode) {
        return Ok(Insn {
            dst: name,
            imm: Some(opcode as u16),
            disp: Some(direction),
            cost_repeat: if repeat { Some(21) } else { None },
            ..base(addr, 2, "block", 16)
        });
    }
    let pair = RP[((opcode >> 4) & 3) as usize];
    let reg = R8[((opcode >> 3) & 7) as usize];
    Ok(match opcode {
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
    let (mem, jp_reg) = if reg == "ix" {
        ("(ix+d)", "(ix)")
    } else {
        ("(iy+d)", "(iy)")
    };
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
        0xCB => return decode_indexed_cb(data, addr, base_addr, reg),
        0x09 | 0x19 | 0x39 => Insn {
            src: RP[((opcode >> 4) & 3) as usize],
            ..on_reg("add16", 15)
        },
        0x29 => Insn {
            src: reg,
            ..on_reg("add16", 15)
        },
        0x21 => Insn {
            dst: reg,
            ..with_word("ld16", 14)?
        },
        0x22 => Insn {
            dst: "(nn)",
            src: reg,
            ..with_word("ld16_mem", 20)?
        },
        0x2A => Insn {
            dst: reg,
            src: "(nn)",
            ..with_word("ld16_mem", 20)?
        },
        0x23 => on_reg("inc16", 10),
        0x2B => on_reg("dec16", 10),
        0x34 => on_mem("inc", 23)?,
        0x35 => on_mem("dec", 23)?,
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
        0xE1 => on_reg("pop", 14),
        0xE5 => on_reg("push", 15),
        0xE3 => Insn {
            dst: "(sp)",
            src: reg,
            ..on_reg("ex", 23)
        },
        0xE9 => Insn {
            dst: jp_reg,
            ..on_reg("jp", 8)
        },
        0xF9 => Insn {
            dst: "sp",
            src: reg,
            ..on_reg("ld_sp_hl", 10)
        },
        _ => {
            return Err(DecodeError::Unsupported {
                addr,
                reason: format!("{reg} {opcode:02X}"),
            });
        }
    })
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
    Ok(insn)
}

pub fn decode(data: &[u8], addr: i64, base: i64) -> Result<Insn, DecodeError> {
    let addr = (addr & 0xFFFF) as u16;
    let insn = decode_main(data, addr, base)?;
    if matches!(byte(data, addr as i64, base)?, 0xCB | 0xDD | 0xED | 0xFD) {
        return Ok(Insn { m1: 2, ..insn });
    }
    Ok(insn)
}
