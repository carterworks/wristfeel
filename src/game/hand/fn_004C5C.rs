use crate::prelude::*;

pub fn decompressor_match_kind_bit_shift(cpu: &Cpu) -> Next {
    cpu.sync(0x004C5C)?;
    let flags = cpu.d[0].byte();
    let shifted = flags.wrapping_add(flags);
    cpu.d[0].set_byte(shifted);
    cpu.flags_add(flags, flags);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_MATCH_KIND_BIT_TEST, 0x004C5C)
}
