use crate::prelude::*;

pub fn gameplay_b_effect_x_step(cpu: &Cpu) -> Next {
    cpu.sync(0x011E46)?;

    let shared = read_word(GAMEPLAY_SHARED_VALUE.address);
    if (shared as i16) <= 0x90 {
        cpu.flags_cmp(shared, 0x90);
        cpu.charge(70 + 112 + 70 + 112);
    } else {
        let x_fixed = read_long(EFFECT_X_FIXED.address);
        let reduced = x_fixed.wrapping_sub(0x4000);
        write_long(EFFECT_X_FIXED.address, reduced);
        let x_high_word = (reduced >> 16) as u16;
        cpu.d[0].set_word(x_high_word);
        write_word(GAMEPLAY_SHARED_VALUE.address, x_high_word);
        cpu.flags_move(x_high_word);
        // subi.l sets X and the following moves leave it alone.
        cpu.x.set(x_fixed < 0x4000);
        cpu.charge(70 + 112 + 56 + 224 + 84 + 84 + 112);
    }
    cpu.rts()
}
