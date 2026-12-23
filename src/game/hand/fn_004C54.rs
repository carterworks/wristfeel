use crate::prelude::*;

pub fn decompressor_match_kind_bit_count(cpu: &Cpu) -> Next {
    cpu.sync(0x004C54)?;
    let bits_left = cpu.d[1].word().wrapping_sub(1);
    cpu.d[1].set_word(bits_left);
    if bits_left != 0xFFFF {
        cpu.charge(70);
        cpu.jump(DECOMPRESSOR_MATCH_KIND_BIT_SHIFT, 0x004C54)
    } else {
        cpu.charge(84 + 14);
        cpu.jump(DECOMPRESSOR_MATCH_KIND_FLAGS_RELOAD, 0x004C54)
    }
}
