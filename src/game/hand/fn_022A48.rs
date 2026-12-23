use crate::prelude::*;

pub fn gameplay_d_decrement_counter0_38_clear_y_high(cpu: &Cpu) -> Next {
    cpu.sync(0x022A48)?;

    let counter = GAMEPLAY_SHARED_COUNTER_0.read();
    let remaining = counter.wrapping_sub(0x38);
    GAMEPLAY_SHARED_COUNTER_0.write(remaining);
    object_y_fixed_layout::HIGH_BYTE.write(cpu.a[5].long(), 0);

    cpu.flags_move(0u8);
    // move.b leaves X unchanged from the earlier subi.w.
    cpu.x.set(counter < 0x38);

    cpu.charge(70 + 140 + 112 + 112);
    cpu.rts()
}
