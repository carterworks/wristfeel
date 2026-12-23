use crate::prelude::*;

pub fn decompressor_short_offset_fetch(cpu: &Cpu) -> Next {
    cpu.sync(0x004C7A)?;
    let distance = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    cpu.d[2].set_byte(distance);
    cpu.flags_move(distance);
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_MATCH_LENGTH_BIAS, 0x004C7A)
}
