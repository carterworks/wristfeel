use crate::prelude::*;

pub fn decompressor_long_length_fetch(cpu: &Cpu) -> Next {
    cpu.sync(0x004C9E)?;
    let length = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    cpu.d[3].set_byte(length);
    cpu.flags_move(length);
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_LONG_LENGTH_READ_DONE, 0x004C9E)
}
