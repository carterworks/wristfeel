use crate::prelude::*;

const FRACTION_BITS: u8 = 8;

fn scaled_velocity(velocity: u16) -> u32 {
    sign_extended(velocity) << FRACTION_BITS
}

pub fn routine_570_apply_velocity(cpu: &Cpu) -> Next {
    cpu.sync(0x03FCEE)?;

    let object = cpu.a[0].long();
    let step_x = scaled_velocity(object_slot::VELOCITY_X.read(object));
    cpu.d[1].set_long(step_x);
    OBJECT_03F0_X_FIXED.write(OBJECT_03F0_X_FIXED.read().wrapping_add(step_x));

    let step_y = scaled_velocity(object_slot::VELOCITY_Y.read(object));
    cpu.d[2].set_long(step_y);
    let y = OBJECT_03F0_Y_FIXED.read();
    let moved_y = y.wrapping_add(step_y);
    OBJECT_03F0_Y_FIXED.write(moved_y);
    cpu.flags_add(y, step_y);

    cpu.charge(2 * (84 + 28 + 56 + 112 + 168) + 112);
    cpu.rts()
}
