use crate::prelude::*;

const HIGH_BYTE_SHIFT: u8 = 8;

pub fn decompressor_long_word_high_shift(cpu: &Cpu) -> Next {
    cpu.sync(0x004C8E)?;
    let word = cpu.d[2].long();
    let shifted = word << HIGH_BYTE_SHIFT;
    cpu.d[2].set_long(shifted);
    cpu.flags_move(shifted);
    // asl: X and C take the last bit shifted out, V is set when the bits shifted through the sign
    // differ.
    let is_carried = word >> 24 & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    cpu.v
        .set(word & 0xFF80_0000 != 0 && word & 0xFF80_0000 != 0xFF80_0000);
    cpu.charge(56 + 112);
    cpu.jump(DECOMPRESSOR_LONG_WORD_COMBINE, 0x004C8E)
}
