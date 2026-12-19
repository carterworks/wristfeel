use std::fmt;

use crate::decode::{EA, Insn, Mode, Op, decode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostErrorKind {
    AttributeError,
    KeyError,
}

impl CostErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            CostErrorKind::AttributeError => "AttributeError",
            CostErrorKind::KeyError => "KeyError",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CostError {
    pub kind: CostErrorKind,
    pub message: String,
}

impl fmt::Display for CostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for CostError {}

type Cost = Result<u32, CostError>;

fn operand(ea: &Option<EA>) -> Result<Mode, CostError> {
    ea.map(|ea| ea.mode).ok_or_else(|| CostError {
        kind: CostErrorKind::AttributeError,
        message: "'NoneType' object has no attribute 'mode'".to_string(),
    })
}

fn missing_key(mode: Mode) -> CostError {
    CostError {
        kind: CostErrorKind::KeyError,
        message: format!("'{}'", mode.name()),
    }
}

fn ea_time(mode: Mode, size: u8) -> u32 {
    let (byte_word, long) = match mode {
        Mode::Dreg | Mode::Areg => (0, 0),
        Mode::Ind | Mode::Postinc => (4, 8),
        Mode::Predec => (6, 10),
        Mode::Disp => (8, 12),
        Mode::Index => (10, 14),
        Mode::Absw => (8, 12),
        Mode::Absl => (12, 16),
        Mode::Pcdisp => (8, 12),
        Mode::Pcindex => (10, 14),
        Mode::Imm => (4, 8),
    };
    if size == 4 { long } else { byte_word }
}

fn control_ea(mode: Mode) -> Cost {
    match mode {
        Mode::Ind => Ok(4),
        Mode::Disp | Mode::Absw | Mode::Pcdisp => Ok(8),
        Mode::Index | Mode::Absl | Mode::Pcindex => Ok(12),
        _ => Err(missing_key(mode)),
    }
}

fn jump_ea(mode: Mode) -> Cost {
    match mode {
        Mode::Ind => Ok(4),
        Mode::Disp | Mode::Absw | Mode::Pcdisp => Ok(6),
        Mode::Absl => Ok(8),
        Mode::Index | Mode::Pcindex => Ok(10),
        _ => Err(missing_key(mode)),
    }
}

fn movem_ea(mode: Mode) -> Cost {
    match mode {
        Mode::Ind | Mode::Predec | Mode::Postinc => Ok(0),
        Mode::Disp | Mode::Absw | Mode::Pcdisp => Ok(4),
        Mode::Index | Mode::Pcindex => Ok(6),
        Mode::Absl => Ok(8),
        _ => Err(missing_key(mode)),
    }
}

fn register_base(size: u8) -> u32 {
    if size == 4 { 6 } else { 4 }
}

fn memory_base(size: u8) -> u32 {
    if size == 4 { 12 } else { 8 }
}

fn is_short_source(mode: Mode) -> bool {
    matches!(mode, Mode::Dreg | Mode::Areg | Mode::Imm)
}

fn er_alu(insn: &Insn) -> Cost {
    let size = insn.size;
    let dst = operand(&insn.dst)?;
    if dst == Mode::Dreg {
        let mut extra = 0;
        if size == 4 && insn.op != Op::Cmp && is_short_source(operand(&insn.src)?) {
            extra = 2;
        }
        return Ok(register_base(size) + ea_time(operand(&insn.src)?, size) + extra);
    }
    Ok(memory_base(size) + ea_time(dst, size))
}

fn eor(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    if dst == Mode::Dreg {
        return Ok(if insn.size == 4 { 8 } else { 4 });
    }
    Ok(memory_base(insn.size) + ea_time(dst, insn.size))
}

fn adda(insn: &Insn) -> Cost {
    if insn.size == 4 {
        let src = operand(&insn.src)?;
        let extra = if is_short_source(src) { 2 } else { 0 };
        return Ok(6 + ea_time(src, insn.size) + extra);
    }
    Ok(8 + ea_time(operand(&insn.src)?, insn.size))
}

fn cmpa(insn: &Insn) -> Cost {
    Ok(6 + ea_time(operand(&insn.src)?, insn.size))
}

fn quick(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    Ok(match dst {
        Mode::Areg => 8,
        Mode::Dreg => {
            if insn.size == 4 {
                8
            } else {
                4
            }
        }
        _ => memory_base(insn.size) + ea_time(dst, insn.size),
    })
}

fn extend(insn: &Insn) -> Cost {
    let predec = operand(&insn.src)? == Mode::Predec;
    Ok(match (predec, insn.size == 4) {
        (true, true) => 30,
        (true, false) => 18,
        (false, true) => 8,
        (false, false) => 4,
    })
}

fn bcd(insn: &Insn) -> Cost {
    Ok(if operand(&insn.src)? == Mode::Predec {
        18
    } else {
        6
    })
}

fn rmw(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    if dst == Mode::Dreg {
        return Ok(register_base(insn.size));
    }
    Ok(memory_base(insn.size) + ea_time(dst, insn.size))
}

fn tst(insn: &Insn) -> Cost {
    Ok(4 + ea_time(operand(&insn.dst)?, insn.size))
}

fn tas(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    if dst == Mode::Dreg {
        return Ok(4);
    }
    Ok(10 + ea_time(dst, 1))
}

fn nbcd(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    if dst == Mode::Dreg {
        return Ok(6);
    }
    Ok(8 + ea_time(dst, 1))
}

fn bit(insn: &Insn) -> Cost {
    let is_static = operand(&insn.src)? == Mode::Imm;
    let dst = operand(&insn.dst)?;
    if insn.op == Op::Btst {
        let base = if is_static { 8 } else { 4 };
        return Ok(match dst {
            Mode::Dreg => base + 2,
            Mode::Imm => 10,
            _ => base + ea_time(dst, 1),
        });
    }
    if dst == Mode::Dreg {
        let base = if is_static { 10 } else { 6 };
        return Ok(if insn.op == Op::Bclr { base + 2 } else { base });
    }
    Ok(if is_static { 12 } else { 8 } + ea_time(dst, 1))
}

fn shift(insn: &Insn) -> Cost {
    if insn.src.is_none() {
        return Ok(8 + ea_time(operand(&insn.dst)?, 2));
    }
    Ok(if insn.size == 4 { 8 } else { 6 })
}

fn muldiv(insn: &Insn) -> Cost {
    let base = if matches!(insn.op, Op::Mulu | Op::Muls) {
        38
    } else {
        0
    };
    Ok(base + ea_time(operand(&insn.src)?, 2))
}

fn movem(insn: &Insn) -> Cost {
    if insn.extra.to_mem == Some(true) {
        return Ok(8 + movem_ea(operand(&insn.dst)?)?);
    }
    Ok(12 + movem_ea(operand(&insn.src)?)?)
}

fn scc(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    if dst == Mode::Dreg {
        return Ok(if insn.cond == Some(0) { 6 } else { 4 });
    }
    Ok(8 + ea_time(dst, 1))
}

fn move_cost(insn: &Insn) -> Cost {
    let dst_mode = operand(&insn.dst)?;
    let dst = if dst_mode == Mode::Predec {
        if insn.size == 4 { 8 } else { 4 }
    } else {
        ea_time(dst_mode, insn.size)
    };
    Ok(4 + ea_time(operand(&insn.src)?, insn.size) + dst)
}

fn move_from_sr(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    if dst == Mode::Dreg {
        return Ok(6);
    }
    Ok(8 + ea_time(dst, 2))
}

fn immediate(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    let long = insn.size == 4;
    if dst == Mode::Dreg {
        return Ok(if long { 16 } else { 8 });
    }
    Ok(if long { 20 } else { 12 } + ea_time(dst, insn.size))
}

fn cmpi(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    let long = insn.size == 4;
    if dst == Mode::Dreg {
        return Ok(if long { 14 } else { 8 });
    }
    Ok(if long { 12 } else { 8 } + ea_time(dst, insn.size))
}

pub fn base_cost(insn: &Insn) -> Cost {
    match insn.op {
        Op::Illegal => Ok(0),
        Op::Add | Op::Sub | Op::And | Op::Or | Op::Cmp => er_alu(insn),
        Op::Eor => eor(insn),
        Op::Adda | Op::Suba => adda(insn),
        Op::Cmpa => cmpa(insn),
        Op::Addq | Op::Subq => quick(insn),
        Op::Addx | Op::Subx => extend(insn),
        Op::Abcd | Op::Sbcd => bcd(insn),
        Op::Cmpm => Ok(if insn.size == 4 { 20 } else { 12 }),
        Op::Neg | Op::Negx | Op::Not | Op::Clr => rmw(insn),
        Op::Tst => tst(insn),
        Op::Tas => tas(insn),
        Op::Nbcd => nbcd(insn),
        Op::Btst | Op::Bchg | Op::Bclr | Op::Bset => bit(insn),
        Op::Asl | Op::Asr | Op::Lsl | Op::Lsr | Op::Rol | Op::Ror | Op::Roxl | Op::Roxr => {
            shift(insn)
        }
        Op::Mulu | Op::Muls | Op::Divu | Op::Divs => muldiv(insn),
        Op::Movem => movem(insn),
        Op::Movep => Ok(if insn.size == 4 { 24 } else { 16 }),
        Op::Lea => control_ea(operand(&insn.src)?),
        Op::Pea => Ok(8 + control_ea(operand(&insn.src)?)?),
        Op::Jmp => Ok(4 + jump_ea(operand(&insn.src)?)?),
        Op::Jsr => Ok(12 + jump_ea(operand(&insn.src)?)?),
        Op::Scc => scc(insn),
        Op::Move => move_cost(insn),
        Op::Movea => Ok(4 + ea_time(operand(&insn.src)?, insn.size)),
        Op::MoveFromSr => move_from_sr(insn),
        Op::MoveToCcr | Op::MoveToSr => Ok(12 + ea_time(operand(&insn.src)?, 2)),
        Op::Ori | Op::Andi | Op::Subi | Op::Addi | Op::Eori => immediate(insn),
        Op::Cmpi => cmpi(insn),
        Op::Chk => Ok(10 + ea_time(operand(&insn.src)?, 2)),
        Op::Swap | Op::Ext | Op::Moveq | Op::MoveUsp => Ok(4),
        Op::Exg => Ok(6),
        Op::OriCcr | Op::AndiCcr | Op::EoriCcr | Op::OriSr | Op::AndiSr | Op::EoriSr => Ok(20),
        Op::Bra | Op::Bcc => Ok(10),
        Op::Bsr => Ok(18),
        Op::Dbcc => Ok(12),
        Op::Link => Ok(16),
        Op::Unlk => Ok(12),
        Op::Trap | Op::Trapv | Op::Nop | Op::Stop => Ok(4),
        Op::Reset => Ok(0),
        Op::Rte | Op::Rtr => Ok(20),
        Op::Rts => Ok(16),
    }
}

fn decode_word(word: u16) -> Insn {
    let mut rom = [0u8; 2 + 32];
    rom[..2].copy_from_slice(&word.to_be_bytes());
    decode(&rom, 0)
}

pub fn opcode_table() -> Vec<u8> {
    (0..=u16::MAX)
        .map(|word| base_cost(&decode_word(word)).expect("every decoded opcode has a cost") as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::Extra;

    #[test]
    fn table_covers_every_opcode() {
        let table = opcode_table();
        assert_eq!(table.len(), 0x10000);
        assert_eq!(table[0x4E75], 16);
        assert_eq!(table[0x4E71], 4);
        assert_eq!(table[0x4AFC], 0);
    }

    #[test]
    fn malformed_instructions_fail_like_python() {
        let movem = Insn {
            extra: Extra {
                to_mem: Some(true),
                ..Extra::default()
            },
            ..Insn::new(0, 2, Op::Movem)
        };
        let error = base_cost(&movem).unwrap_err();
        assert_eq!(error.kind, CostErrorKind::AttributeError);
        assert_eq!(error.message, "'NoneType' object has no attribute 'mode'");
        let lea = Insn {
            src: Some(EA::new(Mode::Dreg)),
            ..Insn::new(0, 2, Op::Lea)
        };
        let error = base_cost(&lea).unwrap_err();
        assert_eq!(error.kind, CostErrorKind::KeyError);
        assert_eq!(error.message, "'dreg'");
    }
}
