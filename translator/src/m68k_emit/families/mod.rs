use crate::m68k_core::{Insn, Op};

use crate::m68k_emit::emit::{Ctx, Flow};
use crate::text::Error;

mod arith;
mod bit;
mod flow;
mod logic;
mod misc;
mod r#move;
mod muldiv;
mod shift;
mod system;

pub type Emitter = fn(&mut Ctx<'_>, &mut dyn Flow, &Insn) -> Result<(), Error>;

/// The emitter of `op`, or `None` for an instruction the game never uses.
pub fn emitter(op: Op) -> Option<Emitter> {
    Some(match op {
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
        Op::Cmp => arith::emit_cmp,
        Op::Cmpa => arith::emit_cmpa,
        Op::Cmpi => arith::emit_cmpi,
        Op::Neg => arith::emit_neg,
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
        Op::Btst => bit::emit_btst,
        Op::Bchg => bit::emit_bchg,
        Op::Bclr => bit::emit_bclr,
        Op::Bset => bit::emit_bset,
        Op::Mulu => muldiv::emit_mulu,
        Op::Muls => muldiv::emit_muls,
        Op::Divu => muldiv::emit_divu,
        Op::Divs => muldiv::emit_divs,
        Op::Movem => misc::emit_movem,
        Op::Swap => misc::emit_swap,
        Op::Ext => misc::emit_ext,
        Op::Exg => misc::emit_exg,
        Op::MoveFromSr => system::emit_move_from_sr,
        Op::MoveToSr => system::emit_move_to_sr,
        Op::MoveUsp => system::emit_move_usp,
        Op::OriSr => system::emit_ori_sr,
        Op::AndiSr => system::emit_andi_sr,
        Op::Rte => system::emit_rte,
        Op::Trap => system::emit_trap,
        Op::Illegal
        | Op::OriCcr
        | Op::AndiCcr
        | Op::EoriCcr
        | Op::EoriSr
        | Op::Movep
        | Op::Chk
        | Op::MoveToCcr
        | Op::Negx
        | Op::Nbcd
        | Op::Tas
        | Op::Link
        | Op::Unlk
        | Op::Reset
        | Op::Stop
        | Op::Trapv
        | Op::Rtr
        | Op::Sbcd
        | Op::Subx
        | Op::Cmpm
        | Op::Abcd
        | Op::Roxr => return None,
    })
}
