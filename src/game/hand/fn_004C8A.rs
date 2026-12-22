use crate::prelude::*;

pub fn decompressor_long_word_low_fetch(cpu: &Cpu) -> Next {
    cpu.sync(0x004C8A)?;
    let low_byte = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    cpu.d[6].set_byte(low_byte);
    cpu.flags_move(low_byte);
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_LONG_WORD_HIGH_FETCH, 0x004C8A)
}
