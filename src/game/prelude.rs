//! Everything a hand-written function may use.

pub use crate::names::*;
pub use ristar_platform::bus::{
    read_byte, read_long, read_word, write_byte, write_long, write_word,
};
pub use ristar_platform::cpu::{
    Cpu, Next, divs_cycles, divu_cycles, muls_extra_cycles, mulu_extra_cycles, short_address,
    sign_extended,
};
