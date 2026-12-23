use crate::prelude::*;

const BITS_AFTER_FIRST: u32 = 7;

pub fn decompressor_short_length_high_flags_count_reset(cpu: &Cpu) -> Next {
    cpu.sync(0x004C68)?;
    cpu.d[1].set_long(BITS_AFTER_FIRST);
    cpu.flags_move(BITS_AFTER_FIRST);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_SHORT_LENGTH_HIGH_BIT_SHIFT, 0x004C68)
}
