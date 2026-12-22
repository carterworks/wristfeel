use crate::prelude::*;

const SUBPIXEL_SHIFT: u8 = 8;

pub fn object_accelerate_and_move(cpu: &Cpu) -> Next {
    cpu.sync(0x055D36)?;
    let object = cpu.a[0].long();
    let x = object_slot::POSITION_X.read(object);
    let acceleration_x = timed_child_object::ACCELERATION_X.read(object);
    let velocity_x = object_slot::VELOCITY_X
        .read(object)
        .wrapping_add(acceleration_x);
    object_slot::VELOCITY_X.write(object, velocity_x);
    let step_x = sign_extended(velocity_x) << SUBPIXEL_SHIFT;
    let moved_x = x.wrapping_add(step_x);
    object_slot::POSITION_X.write(object, moved_x);
    cpu.d[1].set_long(moved_x);
    cpu.d[2].set_long(step_x);
    cpu.d[3].set_word(acceleration_x);
    cpu.flags_move(moved_x);
    // add.l d2,d1 is the last instruction before the sync that sets X
    cpu.x.set((u64::from(x) + u64::from(step_x)) >> 32 != 0);
    cpu.charge(112 + 84 + 84 + 28 + 84 + 28 + 56 + 112 + 56 + 112);
    cpu.sync(0x055D52)?;

    let y = object_slot::POSITION_Y.read(object);
    let acceleration_y = timed_child_object::ACCELERATION_Y.read(object);
    let velocity_y = object_slot::VELOCITY_Y
        .read(object)
        .wrapping_add(acceleration_y);
    object_slot::VELOCITY_Y.write(object, velocity_y);
    let step_y = sign_extended(velocity_y) << SUBPIXEL_SHIFT;
    let moved_y = y.wrapping_add(step_y);
    object_slot::POSITION_Y.write(object, moved_y);
    cpu.d[2].set_long(moved_y);
    cpu.d[3].set_long(step_y);
    cpu.d[4].set_word(acceleration_y);
    cpu.flags_move(moved_y);
    // add.l d3,d2 is the last instruction that sets X
    cpu.x.set((u64::from(y) + u64::from(step_y)) >> 32 != 0);
    cpu.charge(112 + 84 + 84 + 28 + 84 + 28 + 56 + 112 + 56 + 112 + 112);
    cpu.rts()
}
