use crate::prelude::*;

pub fn gameplay_d_increment_counter1_40_set_y_high_7e(cpu: &Cpu) -> Next {
    cpu.sync(0x022A50)?;

    let counter = GAMEPLAY_SHARED_COUNTER_1.read();
    let updated = counter.wrapping_add(0x40);
    GAMEPLAY_SHARED_COUNTER_1.write(updated);
    cpu.flags_add(counter, 0x40);

    object_y_fixed_layout::HIGH_BYTE.write(cpu.a[5].long(), 0x7E);
    cpu.flags_move(0x7E_u8);

    cpu.charge(70 + 140 + 112 + 112);
    cpu.rts()
}
