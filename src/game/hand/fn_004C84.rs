use crate::prelude::*;

pub fn decompressor_match_copy_count(cpu: &Cpu) -> Next {
    cpu.sync(0x004C84)?;
    let bytes_left = cpu.d[3].word().wrapping_sub(1);
    cpu.d[3].set_word(bytes_left);
    if bytes_left != 0xFFFF {
        cpu.charge(70);
        cpu.jump(DECOMPRESSOR_MATCH_COPY_BYTE, 0x004C84)
    } else {
        cpu.charge(84 + 14);
        cpu.jump(DECOMPRESSOR_MATCH_DONE, 0x004C84)
    }
}
