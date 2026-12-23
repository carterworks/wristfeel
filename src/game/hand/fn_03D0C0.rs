use crate::prelude::*;

const FRACTION_BITS: u8 = 8;

fn scaled_velocity(velocity: u16) -> u32 {
    sign_extended(velocity) << FRACTION_BITS
}

pub fn anchor_apply_velocity(cpu: &Cpu) -> Next {
    cpu.sync(0x03D0C0)?;

    let object = cpu.a[0].long();
    let step_x = scaled_velocity(object_slot::VELOCITY_X.read(object));
    cpu.d[1].set_long(step_x);
    ANCHOR_X_FIXED.write(ANCHOR_X_FIXED.read().wrapping_add(step_x));

    let step_y = scaled_velocity(object_slot::VELOCITY_Y.read(object));
    cpu.d[2].set_long(step_y);
    let y = ANCHOR_Y_FIXED.read();
    let moved_y = y.wrapping_add(step_y);
    ANCHOR_Y_FIXED.write(moved_y);
    cpu.flags_add(y, step_y);

    cpu.charge(2 * (84 + 28 + 56 + 112 + 168) + 112);
    cpu.rts()
}
