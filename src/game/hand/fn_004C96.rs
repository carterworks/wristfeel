use crate::prelude::*;

const LENGTH_BITS: u8 = 3;

pub fn decompressor_long_offset_extract(cpu: &Cpu) -> Next {
    cpu.sync(0x004C96)?;
    let word = cpu.d[2].long();
    let distance = (word as i32 >> LENGTH_BITS) as u32;
    cpu.d[2].set_long(distance);
    cpu.flags_move(distance);
    // asr: X and C take the last bit shifted out.
    let is_carried = word >> 2 & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    cpu.charge(56 + 42);
    cpu.jump(DECOMPRESSOR_LONG_LENGTH_EXTRACT, 0x004C96)
}
