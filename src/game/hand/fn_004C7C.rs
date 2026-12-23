use crate::prelude::*;

pub fn decompressor_match_length_bias(cpu: &Cpu) -> Next {
    cpu.sync(0x004C7C)?;
    let length = cpu.d[3].word();
    let biased = length.wrapping_add(1);
    cpu.d[3].set_word(biased);
    cpu.flags_add(length, 1);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_MATCH_SOURCE_START, 0x004C7C)
}
