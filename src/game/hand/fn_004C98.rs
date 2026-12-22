use crate::prelude::*;

const LENGTH_MASK: u16 = 0x0007;

pub fn decompressor_long_length_extract(cpu: &Cpu) -> Next {
    cpu.sync(0x004C98)?;
    let length = cpu.d[3].word() & LENGTH_MASK;
    cpu.d[3].set_word(length);
    cpu.flags_move(length);
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_LONG_LENGTH_TEST, 0x004C98)
}
