use crate::prelude::*;

const BITS_AFTER_FIRST: u32 = 7;

pub fn decompressor_command_flags_count_reset(cpu: &Cpu) -> Next {
    cpu.sync(0x004C4C)?;
    cpu.d[1].set_long(BITS_AFTER_FIRST);
    cpu.flags_move(BITS_AFTER_FIRST);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_COMMAND_BIT_SHIFT, 0x004C4C)
}
