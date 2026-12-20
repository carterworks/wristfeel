//! The instruction families (`tools/m68k/families/`): one module per family,
//! each holding the emitters of its operations, and the registry that maps an
//! operation to its family and emitter.

use m68k_core::{Insn, Op};

use crate::emit::{Ctx, EmitError, Flow};

mod arith;
mod bcd;
mod bit;
mod flow;
mod logic;
mod misc;
mod r#move;
mod muldiv;
mod shift;
mod system;

#[cfg(test)]
mod test_support;

/// The emitter of one operation: appends the instruction's C lines to the
/// context, using the flow for control transfers.
pub type Emitter = fn(&mut Ctx<'_>, &mut dyn Flow, &Insn) -> Result<(), EmitError>;

/// An instruction family (Python `FAMILY_NAMES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    /// The `move` family.
    Move,
    /// The `arith` family.
    Arith,
    /// The `flow` family.
    Flow,
    /// The `logic` family.
    Logic,
    /// The `shift` family.
    Shift,
    /// The `bit` family.
    Bit,
    /// The `muldiv` family.
    MulDiv,
    /// The `bcd` family.
    Bcd,
    /// The `system` family.
    System,
    /// The `misc` family.
    Misc,
}

impl Family {
    /// Every family, in the order of Python's `FAMILY_NAMES`.
    pub const ALL: [Family; 10] = [
        Family::Move,
        Family::Arith,
        Family::Flow,
        Family::Logic,
        Family::Shift,
        Family::Bit,
        Family::MulDiv,
        Family::Bcd,
        Family::System,
        Family::Misc,
    ];

    /// Returns the family's Python name, such as `"muldiv"`.
    pub fn name(self) -> &'static str {
        match self {
            Family::Move => "move",
            Family::Arith => "arith",
            Family::Flow => "flow",
            Family::Logic => "logic",
            Family::Shift => "shift",
            Family::Bit => "bit",
            Family::MulDiv => "muldiv",
            Family::Bcd => "bcd",
            Family::System => "system",
            Family::Misc => "misc",
        }
    }

    /// Returns the family of `op` (Python `FAMILY_OF`).
    pub fn of(op: Op) -> Family {
        match op {
            Op::Move | Op::Movea | Op::Moveq | Op::Lea | Op::Pea | Op::Clr | Op::Tst => {
                Family::Move
            }
            Op::Add
            | Op::Adda
            | Op::Addi
            | Op::Addq
            | Op::Addx
            | Op::Sub
            | Op::Suba
            | Op::Subi
            | Op::Subq
            | Op::Subx
            | Op::Cmp
            | Op::Cmpa
            | Op::Cmpi
            | Op::Cmpm
            | Op::Neg
            | Op::Negx => Family::Arith,
            Op::Bra
            | Op::Bcc
            | Op::Bsr
            | Op::Dbcc
            | Op::Scc
            | Op::Jmp
            | Op::Jsr
            | Op::Rts
            | Op::Nop => Family::Flow,
            Op::And | Op::Andi | Op::Or | Op::Ori | Op::Eor | Op::Eori | Op::Not => Family::Logic,
            Op::Asl | Op::Asr | Op::Lsl | Op::Lsr | Op::Rol | Op::Ror | Op::Roxl | Op::Roxr => {
                Family::Shift
            }
            Op::Btst | Op::Bchg | Op::Bclr | Op::Bset => Family::Bit,
            Op::Mulu | Op::Muls | Op::Divu | Op::Divs => Family::MulDiv,
            Op::Abcd | Op::Sbcd | Op::Nbcd => Family::Bcd,
            Op::MoveFromSr
            | Op::MoveToSr
            | Op::MoveToCcr
            | Op::MoveUsp
            | Op::OriCcr
            | Op::OriSr
            | Op::AndiCcr
            | Op::AndiSr
            | Op::EoriCcr
            | Op::EoriSr
            | Op::Rte
            | Op::Rtr
            | Op::Trap
            | Op::Trapv
            | Op::Chk
            | Op::Stop
            | Op::Reset
            | Op::Illegal => Family::System,
            Op::Movem
            | Op::Movep
            | Op::Link
            | Op::Unlk
            | Op::Swap
            | Op::Ext
            | Op::Exg
            | Op::Tas => Family::Misc,
        }
    }
}

/// Returns the emitter of `op`; every operation the decoder produces has one.
pub fn emitter(op: Op) -> Emitter {
    match op {
        Op::Move => r#move::emit_move,
        Op::Movea => r#move::emit_movea,
        Op::Moveq => r#move::emit_moveq,
        Op::Lea => r#move::emit_lea,
        Op::Pea => r#move::emit_pea,
        Op::Clr => r#move::emit_clr,
        Op::Tst => r#move::emit_tst,
        Op::Add => arith::emit_add,
        Op::Adda => arith::emit_adda,
        Op::Addi => arith::emit_addi,
        Op::Addq => arith::emit_addq,
        Op::Addx => arith::emit_addx,
        Op::Sub => arith::emit_sub,
        Op::Suba => arith::emit_suba,
        Op::Subi => arith::emit_subi,
        Op::Subq => arith::emit_subq,
        Op::Subx => arith::emit_subx,
        Op::Cmp => arith::emit_cmp,
        Op::Cmpa => arith::emit_cmpa,
        Op::Cmpi => arith::emit_cmpi,
        Op::Cmpm => arith::emit_cmpm,
        Op::Neg => arith::emit_neg,
        Op::Negx => arith::emit_negx,
        Op::Bra => flow::emit_bra,
        Op::Bcc => flow::emit_bcc,
        Op::Bsr => flow::emit_bsr,
        Op::Dbcc => flow::emit_dbcc,
        Op::Scc => flow::emit_scc,
        Op::Jmp => flow::emit_jmp,
        Op::Jsr => flow::emit_jsr,
        Op::Rts => flow::emit_rts,
        Op::Nop => flow::emit_nop,
        Op::And => logic::emit_and,
        Op::Andi => logic::emit_andi,
        Op::Or => logic::emit_or,
        Op::Ori => logic::emit_ori,
        Op::Eor => logic::emit_eor,
        Op::Eori => logic::emit_eori,
        Op::Not => logic::emit_not,
        Op::Asl => shift::emit_asl,
        Op::Asr => shift::emit_asr,
        Op::Lsl => shift::emit_lsl,
        Op::Lsr => shift::emit_lsr,
        Op::Rol => shift::emit_rol,
        Op::Ror => shift::emit_ror,
        Op::Roxl => shift::emit_roxl,
        Op::Roxr => shift::emit_roxr,
        Op::Btst => bit::emit_btst,
        Op::Bchg => bit::emit_bchg,
        Op::Bclr => bit::emit_bclr,
        Op::Bset => bit::emit_bset,
        Op::Mulu => muldiv::emit_mulu,
        Op::Muls => muldiv::emit_muls,
        Op::Divu => muldiv::emit_divu,
        Op::Divs => muldiv::emit_divs,
        Op::Abcd => bcd::emit_abcd,
        Op::Sbcd => bcd::emit_sbcd,
        Op::Nbcd => bcd::emit_nbcd,
        Op::Movem => misc::emit_movem,
        Op::Movep => misc::emit_movep,
        Op::Link => misc::emit_link,
        Op::Unlk => misc::emit_unlk,
        Op::Swap => misc::emit_swap,
        Op::Ext => misc::emit_ext,
        Op::Exg => misc::emit_exg,
        Op::Tas => misc::emit_tas,
        Op::MoveFromSr => system::emit_move_from_sr,
        Op::MoveToSr => system::emit_move_to_sr,
        Op::MoveToCcr => system::emit_move_to_ccr,
        Op::MoveUsp => system::emit_move_usp,
        Op::OriCcr => system::emit_ori_ccr,
        Op::OriSr => system::emit_ori_sr,
        Op::AndiCcr => system::emit_andi_ccr,
        Op::AndiSr => system::emit_andi_sr,
        Op::EoriCcr => system::emit_eori_ccr,
        Op::EoriSr => system::emit_eori_sr,
        Op::Rte => system::emit_rte,
        Op::Rtr => system::emit_rtr,
        Op::Trap => system::emit_trap,
        Op::Trapv => system::emit_trapv,
        Op::Chk => system::emit_chk,
        Op::Stop => system::emit_stop,
        Op::Reset => system::emit_reset,
        Op::Illegal => system::emit_illegal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_keep_the_python_order_and_names() {
        let names: Vec<&str> = Family::ALL.iter().map(|family| family.name()).collect();
        assert_eq!(
            names,
            [
                "move", "arith", "flow", "logic", "shift", "bit", "muldiv", "bcd", "system", "misc"
            ]
        );
    }

    #[test]
    fn family_of_sorts_operations() {
        assert_eq!(Family::of(Op::Moveq), Family::Move);
        assert_eq!(Family::of(Op::Cmpm), Family::Arith);
        assert_eq!(Family::of(Op::Dbcc), Family::Flow);
        assert_eq!(Family::of(Op::Roxr), Family::Shift);
        assert_eq!(Family::of(Op::Divs), Family::MulDiv);
        assert_eq!(Family::of(Op::Illegal), Family::System);
        assert_eq!(Family::of(Op::Tas), Family::Misc);
    }

    #[test]
    fn emitter_runs_the_operation_s_emitter() {
        let nop = Insn::new(0, 2, Op::Nop);
        let mut ctx = Ctx::for_insn(&nop);
        emitter(Op::Nop)(&mut ctx, &mut crate::emit::TestFlow, &nop).expect("nop emits");
        assert!(ctx.lines().is_empty());

        let rts = Insn::new(0, 2, Op::Rts);
        let mut ctx = Ctx::for_insn(&rts);
        emitter(Op::Rts)(&mut ctx, &mut crate::emit::TestFlow, &rts).expect("rts emits");
        assert_eq!(ctx.lines()[0], "uint32_t ret0 = rd32(c->a[7]);");
    }
}
