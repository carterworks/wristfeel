use crate::prelude::*;

pub fn gameplay_b_set_effect_x_260(cpu: &Cpu) -> Next {
    cpu.sync(0x011E42)?;

    write_word(GAMEPLAY_SHARED_VALUE.address, 0x0260);
    write_long(EFFECT_X_FIXED.address, 0x0260_0000);
    cpu.flags_move(0x0260_0000_u32);

    cpu.charge(70 + 112 + 168 + 112);
    cpu.rts()
}
