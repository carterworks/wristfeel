use crate::prelude::*;

pub fn decompressor_command_bit_shift(cpu: &Cpu) -> Next {
    cpu.sync(0x004C4E)?;
    let flags = cpu.d[0].byte();
    let shifted = flags.wrapping_add(flags);
    cpu.d[0].set_byte(shifted);
    cpu.flags_add(flags, flags);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_COMMAND_BIT_TEST, 0x004C4E)
}
