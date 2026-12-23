use crate::prelude::*;

pub fn gameplay_d_decrement_counter1_40_clear_y_high(cpu: &Cpu) -> Next {
    cpu.sync(0x022A4C)?;

    let counter = GAMEPLAY_SHARED_COUNTER_1.read();
    let remaining = counter.wrapping_sub(0x40);
    GAMEPLAY_SHARED_COUNTER_1.write(remaining);
    cpu.flags_sub(counter, 0x40);

    let object = cpu.a[5].long();
    object_y_fixed_layout::HIGH_BYTE.write(object, 0);
    cpu.flags_move(0u8);

    cpu.charge(70 + 140 + 112 + 112);
    cpu.rts()
}
