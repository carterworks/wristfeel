use crate::prelude::*;

const EMPTY_LENGTH: u32 = 0;

pub fn decompressor_short_length_clear(cpu: &Cpu) -> Next {
    cpu.sync(0x004C60)?;
    cpu.d[3].set_long(EMPTY_LENGTH);
    cpu.flags_move(EMPTY_LENGTH);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_SHORT_LENGTH_HIGH_BIT_COUNT, 0x004C60)
}
