use crate::prelude::*;

const PUSH_STEP: u16 = 0x0020;
const FACING_FLIPPED_BIT: u8 = 0x01;

pub fn object_velocity_x_push_by_facing(cpu: &Cpu) -> Next {
    cpu.sync(0x019492)?;

    let object = cpu.a[0].long();
    let flipped = object_slot::FACING.read(object) & FACING_FLIPPED_BIT != 0;
    let step = if flipped {
        PUSH_STEP.wrapping_neg()
    } else {
        PUSH_STEP
    };
    let velocity = object_slot::VELOCITY_X.read(object);
    let pushed = velocity.wrapping_add(step);

    object_slot::VELOCITY_X.write(object, pushed);
    cpu.d[1].set_word(step);
    cpu.flags_add(velocity, step);

    if flipped {
        cpu.charge(56 + 112 + 56 + 56 + 112 + 112);
    } else {
        cpu.charge(56 + 112 + 70 + 112 + 112);
    }
    cpu.rts()
}
