use crate::prelude::*;

const FRACTION_BITS: u8 = 8;

fn half_step(velocity: u16) -> u32 {
    ((velocity as i16 >> 1) as u32) << FRACTION_BITS
}

pub fn object_slot_step_back_half_velocity(cpu: &Cpu) -> Next {
    cpu.sync(0x0323DE)?;

    let object = cpu.a[0].long();
    let step_x = half_step(object_slot::VELOCITY_X.read(object));
    let x = object_slot::POSITION_X.read(object);
    object_slot::POSITION_X.write(object, x.wrapping_sub(step_x));
    cpu.flags_sub(x, step_x);
    let velocity_y = object_slot::VELOCITY_Y.read(object);
    cpu.d[0].set_long(step_x & 0xFFFF_0000 | u32::from(velocity_y));
    cpu.flags_move(velocity_y);
    cpu.charge(84 + 28 + 56 + 14 + 56 + 112 + 168 + 84);

    cpu.sync(0x0323F0)?;
    let step_y = half_step(velocity_y);
    cpu.d[0].set_long(step_y);
    let y = object_slot::POSITION_Y.read(object);
    object_slot::POSITION_Y.write(object, y.wrapping_sub(step_y));
    cpu.flags_sub(y, step_y);
    cpu.charge(28 + 56 + 14 + 56 + 112 + 168 + 112);
    cpu.rts()
}
