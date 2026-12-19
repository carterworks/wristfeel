//! The 68000 instruction emitter of the static translator, a port of
//! `tools/m68k/emit.py` and `tools/m68k/families/`.
//!
//! [`emit_insn`] turns one decoded instruction (`m68k_core::Insn`) into the
//! lines of one C block; a [`Flow`] decides what its control transfers
//! become. The output is byte for byte what the Python emits
//! (`tests/translator/check_m68k_emit.py` checks it).

#![warn(missing_docs)]

pub mod emit;
pub mod families;

pub use emit::{
    CValue, Ctx, EmitError, Field, FlagInputs, Flow, Operand, Size, TestFlow, Unsupported,
    cond_expr, condition, dst, ea_addr, ea_preload_addr, ea_read, ea_read_modify, ea_write,
    emit_insn, flag_add, flag_cmp, flag_sub, is_supported_op, mask_literal, mask_result,
    materialize, materialize_expression, py_hex, set_logic_flags, set_nz, set_vc_clear,
    sign_extend_word, size, src, supported, target, u32_literal, write_predecrement_long,
};
pub use families::{Emitter, Family, emitter};
