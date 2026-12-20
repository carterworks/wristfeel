//! Base 68000 cycle cost of a decoded instruction (`tools/m68k/cycles.py`).
//!
//! The cost comes from the M68000 user's manual timing tables: an effective-address time plus
//! a per-instruction base, with the reference emulator's values (docs/hw/timing_spec_2.md 2.8).
//! Where the time depends on data (taken branches aside: DIVU/DIVS, the MOVEM register count,
//! BCHG/BCLR/BSET on a high bit), the table holds the part that does not and the translated
//! code adds the rest at run time.

use thiserror::Error;

use crate::decode::{EA, Insn, Mode, Op, decode};

/// The Python exception class [`base_cost`] would raise for a malformed instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostErrorKind {
    /// An operand the cost rule reads is `None`.
    AttributeError,
    /// An operand's mode is not in the rule's timing table (for example `lea d0`).
    KeyError,
}

impl CostErrorKind {
    /// Returns the Python class name, `"AttributeError"` or `"KeyError"`.
    pub fn name(self) -> &'static str {
        match self {
            CostErrorKind::AttributeError => "AttributeError",
            CostErrorKind::KeyError => "KeyError",
        }
    }
}

/// Why [`base_cost`] could not price an instruction; never produced for a decoded one.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{}: {message}", kind.name())]
pub struct CostError {
    /// The Python exception class.
    pub kind: CostErrorKind,
    /// The exact `str()` of the Python exception.
    pub message: String,
}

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
        Mode::Dreg | Mode::Areg | Mode::Postinc | Mode::Predec | Mode::Imm => {
            Err(missing_key(mode))
        }
    }
}

fn jump_ea(mode: Mode) -> Cost {
    match mode {
        Mode::Ind => Ok(4),
        Mode::Disp | Mode::Absw | Mode::Pcdisp => Ok(6),
        Mode::Absl => Ok(8),
        Mode::Index | Mode::Pcindex => Ok(10),
        Mode::Dreg | Mode::Areg | Mode::Postinc | Mode::Predec | Mode::Imm => {
            Err(missing_key(mode))
        }
    }
}

fn movem_ea(mode: Mode) -> Cost {
    match mode {
        Mode::Ind | Mode::Predec | Mode::Postinc => Ok(0),
        Mode::Disp | Mode::Absw | Mode::Pcdisp => Ok(4),
        Mode::Index | Mode::Pcindex => Ok(6),
        Mode::Absl => Ok(8),
        Mode::Dreg | Mode::Areg | Mode::Imm => Err(missing_key(mode)),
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
        // ADD/SUB/AND/OR.L into Dn cost 2 more with a register or immediate source, as
        // ADDA.L/SUBA.L do; CMP.L does not.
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

fn quick(insn: &Insn) -> Cost {
    let dst = operand(&insn.dst)?;
    if dst == Mode::Areg {
        // ADDQ.W/SUBQ.W An cost 8 like the .l forms.
        return Ok(8);
    }
    if dst == Mode::Dreg {
        return Ok(if insn.size == 4 { 8 } else { 4 });
    }
    Ok(memory_base(insn.size) + ea_time(dst, insn.size))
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

fn register_or_memory(insn: &Insn, register: u32, memory_base: u32) -> Cost {
    let dst = operand(&insn.dst)?;
    if dst == Mode::Dreg {
        return Ok(register);
    }
    Ok(memory_base + ea_time(dst, 1))
}

fn bit(insn: &Insn) -> Cost {
    let is_static = operand(&insn.src)? == Mode::Imm;
    let dst = operand(&insn.dst)?;
    if insn.op == Op::Btst {
        let base = if is_static { 8 } else { 4 };
        if dst == Mode::Dreg {
            return Ok(base + 2);
        }
        if dst == Mode::Imm {
            return Ok(10);
        }
        return Ok(base + ea_time(dst, 1));
    }
    if dst == Mode::Dreg {
        // The register forms of BCLR cost 2 more than BCHG/BSET; the memory forms do not.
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
    let set_always = insn.cond == Some(0);
    register_or_memory(insn, if set_always { 6 } else { 4 }, 8)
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

fn immediate(insn: &Insn, register: [u32; 2], memory: [u32; 2]) -> Cost {
    let dst = operand(&insn.dst)?;
    let long = usize::from(insn.size == 4);
    if dst == Mode::Dreg {
        return Ok(register[long]);
    }
    Ok(memory[long] + ea_time(dst, insn.size))
}

/// Returns the base cycle cost of `insn` (`base_cost(insn)`): 0 for `illegal`, otherwise the
/// timing-table cost of its form without the data-dependent part.
///
/// # Errors
///
/// Only for an instruction [`decode`] never produces: [`CostErrorKind::AttributeError`] when an
/// operand the rule needs is missing, [`CostErrorKind::KeyError`] when its mode has no time in
/// the rule's table. The kind and message are those of the Python exception.
///
/// ```
/// use m68k_core::{base_cost, decode};
///
/// let add_long = decode(&[0xD0, 0x81], 0);
/// assert_eq!(base_cost(&add_long), Ok(8));
/// let move_word = decode(&[0x32, 0x28, 0x00, 0x04], 0);
/// assert_eq!(base_cost(&move_word), Ok(12));
/// ```
pub fn base_cost(insn: &Insn) -> Result<u32, CostError> {
    match insn.op {
        Op::Illegal => Ok(0),
        Op::Add | Op::Sub | Op::And | Op::Or | Op::Cmp => er_alu(insn),
        Op::Eor => eor(insn),
        Op::Adda | Op::Suba => adda(insn),
        Op::Cmpa => Ok(6 + ea_time(operand(&insn.src)?, insn.size)),
        Op::Addq | Op::Subq => quick(insn),
        Op::Addx | Op::Subx => extend(insn),
        Op::Abcd | Op::Sbcd => bcd(insn),
        Op::Cmpm => Ok(if insn.size == 4 { 20 } else { 12 }),
        Op::Neg | Op::Negx | Op::Not | Op::Clr => rmw(insn),
        Op::Tst => Ok(4 + ea_time(operand(&insn.dst)?, insn.size)),
        Op::Tas => register_or_memory(insn, 4, 10),
        Op::Nbcd => register_or_memory(insn, 6, 8),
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
        // The reference charges 16 for ANDI.L Dn like the others; the User's Manual lists 14.
        Op::Ori | Op::Andi | Op::Subi | Op::Addi | Op::Eori => immediate(insn, [8, 16], [12, 20]),
        Op::Cmpi => immediate(insn, [8, 14], [8, 12]),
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

/// Returns the 65536-byte table of [`base_cost`] indexed by opcode word (`opcode_table()`).
///
/// Each word is decoded at address 0 of a 34-byte buffer whose extension words are zero, as
/// the Python does; the oracle's table must equal this one.
pub fn opcode_table() -> Vec<u8> {
    let mut rom = [0u8; 2 + 32];
    (0..=u16::MAX)
        .map(|word| {
            rom[..2].copy_from_slice(&word.to_be_bytes());
            let cost = base_cost(&decode(&rom, 0)).expect("every decoded instruction has a cost");
            u8::try_from(cost).expect("no base cost exceeds 255 cycles")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::Extra;

    fn cost(bytes: &[u8]) -> u32 {
        let mut rom = bytes.to_vec();
        rom.resize(bytes.len() + 8, 0);
        base_cost(&decode(&rom, 0)).unwrap()
    }

    #[test]
    fn table_covers_every_opcode() {
        let table = opcode_table();

        assert_eq!(table.len(), 0x10000);
        assert_eq!(table[0x4E75], 16);
        assert_eq!(table[0x4E71], 4);
        assert_eq!(table[0x4AFC], 0);
    }

    #[test]
    fn alu_rules_match_the_reference() {
        assert_eq!(cost(&[0xD0, 0x81]), 8);
        assert_eq!(cost(&[0xB0, 0x81]), 6);
        assert_eq!(cost(&[0xD1, 0x90]), 20);
        assert_eq!(cost(&[0xB3, 0x80]), 8);
        assert_eq!(cost(&[0xD1, 0xC0]), 8);
        assert_eq!(cost(&[0xD0, 0xC0]), 8);
        assert_eq!(cost(&[0xB0, 0xC8]), 6);
        assert_eq!(cost(&[0x50, 0x48]), 8);
        assert_eq!(cost(&[0x50, 0x40]), 4);
        assert_eq!(cost(&[0x50, 0x90]), 20);
        assert_eq!(cost(&[0xD1, 0x88]), 30);
        assert_eq!(cost(&[0xC1, 0x00]), 6);
        assert_eq!(cost(&[0xC1, 0x08]), 18);
        assert_eq!(cost(&[0xB1, 0x48]), 12);
    }

    #[test]
    fn unary_and_bit_rules_match_the_reference() {
        assert_eq!(cost(&[0x44, 0x80]), 6);
        assert_eq!(cost(&[0x42, 0x50]), 12);
        assert_eq!(cost(&[0x4A, 0x50]), 8);
        assert_eq!(cost(&[0x4A, 0xC0]), 4);
        assert_eq!(cost(&[0x4A, 0xD0]), 14);
        assert_eq!(cost(&[0x48, 0x00]), 6);
        assert_eq!(cost(&[0x48, 0x10]), 12);
        assert_eq!(cost(&[0x08, 0x80, 0x00, 0x01]), 12);
        assert_eq!(cost(&[0x08, 0xC0, 0x00, 0x01]), 10);
        assert_eq!(cost(&[0x01, 0x00]), 6);
        assert_eq!(cost(&[0x01, 0x3C, 0x00, 0x01]), 10);
        assert_eq!(cost(&[0x01, 0xD0]), 12);
        assert_eq!(cost(&[0x50, 0xC0]), 6);
        assert_eq!(cost(&[0x56, 0xC0]), 4);
        assert_eq!(cost(&[0x56, 0xD0]), 12);
    }

    #[test]
    fn shift_muldiv_and_movem_rules_match_the_reference() {
        assert_eq!(cost(&[0xE3, 0x48]), 6);
        assert_eq!(cost(&[0xE3, 0x88]), 8);
        assert_eq!(cost(&[0xE1, 0xD0]), 12);
        assert_eq!(cost(&[0xC0, 0xC1]), 38);
        assert_eq!(cost(&[0x80, 0xD0]), 4);
        assert_eq!(cost(&[0x48, 0xE7, 0xFF, 0xFE]), 8);
        assert_eq!(cost(&[0x4C, 0xDF, 0x7F, 0xFF]), 12);
        assert_eq!(cost(&[0x4C, 0xF9, 0x00, 0x01, 0, 0, 0, 0]), 20);
        assert_eq!(cost(&[0x01, 0x88, 0x00, 0x00]), 16);
        assert_eq!(cost(&[0x01, 0xC8, 0x00, 0x00]), 24);
    }

    #[test]
    fn move_address_and_immediate_rules_match_the_reference() {
        assert_eq!(cost(&[0x32, 0x28, 0x00, 0x04]), 12);
        assert_eq!(cost(&[0x23, 0x00]), 12);
        assert_eq!(cost(&[0x20, 0x40]), 4);
        assert_eq!(cost(&[0x40, 0xC0]), 6);
        assert_eq!(cost(&[0x40, 0xD0]), 12);
        assert_eq!(cost(&[0x46, 0xC0]), 12);
        assert_eq!(cost(&[0x02, 0x80, 0, 0, 0, 0]), 16);
        assert_eq!(cost(&[0x0C, 0x80, 0, 0, 0, 0]), 14);
        assert_eq!(cost(&[0x00, 0x50, 0x00, 0x00]), 16);
        assert_eq!(cost(&[0x0C, 0x50, 0x00, 0x00]), 12);
        assert_eq!(cost(&[0x41, 0xD0]), 4);
        assert_eq!(cost(&[0x48, 0x50]), 12);
        assert_eq!(cost(&[0x4E, 0xD0]), 8);
        assert_eq!(cost(&[0x4E, 0xB9, 0, 0, 0, 0]), 20);
        assert_eq!(cost(&[0x41, 0x90]), 14);
    }

    #[test]
    fn constant_rules_match_the_reference() {
        assert_eq!(cost(&[0x60, 0x02]), 10);
        assert_eq!(cost(&[0x61, 0x02]), 18);
        assert_eq!(cost(&[0x51, 0xC8, 0, 0]), 12);
        assert_eq!(cost(&[0x4E, 0x56, 0, 0]), 16);
        assert_eq!(cost(&[0x4E, 0x5E]), 12);
        assert_eq!(cost(&[0x4E, 0x70]), 0);
        assert_eq!(cost(&[0x4E, 0x73]), 20);
        assert_eq!(cost(&[0x00, 0x3C, 0, 0]), 20);
        assert_eq!(cost(&[0xC1, 0x41]), 6);
        assert_eq!(cost(&[0x48, 0x40]), 4);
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
        let lea = Insn {
            src: Some(EA::new(Mode::Dreg)),
            ..Insn::new(0, 2, Op::Lea)
        };

        let missing = base_cost(&movem).unwrap_err();
        let unknown = base_cost(&lea).unwrap_err();

        assert_eq!(missing.kind, CostErrorKind::AttributeError);
        assert_eq!(missing.message, "'NoneType' object has no attribute 'mode'");
        assert_eq!(unknown.kind, CostErrorKind::KeyError);
        assert_eq!(unknown.to_string(), "KeyError: 'dreg'");
        assert_eq!(CostErrorKind::AttributeError.name(), "AttributeError");
    }

    #[test]
    fn timing_tables_reject_the_same_modes_as_python() {
        assert_eq!(control_ea(Mode::Postinc), Err(missing_key(Mode::Postinc)));
        assert_eq!(jump_ea(Mode::Index), Ok(10));
        assert_eq!(movem_ea(Mode::Imm), Err(missing_key(Mode::Imm)));
        assert_eq!(ea_time(Mode::Absl, 4), 16);
        assert_eq!(ea_time(Mode::Absl, 2), 12);
    }
}
