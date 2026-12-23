use crate::prelude::*;

pub fn decompressor_short_length_high_bit_shift(cpu: &Cpu) -> Next {
    cpu.sync(0x004C6A)?;
    let flags = cpu.d[0].byte();
    let shifted = flags.wrapping_add(flags);
    cpu.d[0].set_byte(shifted);
    cpu.flags_add(flags, flags);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_SHORT_LENGTH_HIGH_BIT_INSERT, 0x004C6A)
}
