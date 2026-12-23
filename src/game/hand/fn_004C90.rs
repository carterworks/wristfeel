use crate::prelude::*;

pub fn decompressor_long_word_combine(cpu: &Cpu) -> Next {
    cpu.sync(0x004C90)?;
    let low_byte = cpu.d[6].byte();
    let high_part = cpu.d[2].byte();
    let combined = low_byte.wrapping_add(high_part);
    cpu.d[2].set_byte(combined);
    cpu.flags_add(high_part, low_byte);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_LONG_LENGTH_COPY, 0x004C90)
}
