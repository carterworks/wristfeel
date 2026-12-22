use crate::prelude::*;

pub fn decompressor_long_word_high_fetch(cpu: &Cpu) -> Next {
    cpu.sync(0x004C8C)?;
    let high_byte = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    cpu.d[2].set_byte(high_byte);
    cpu.flags_move(high_byte);
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_LONG_WORD_HIGH_SHIFT, 0x004C8C)
}
