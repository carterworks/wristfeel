use crate::prelude::*;

fn scaled_velocity(velocity: u16) -> u32 {
    sign_extended(velocity) << 8
}

pub fn object_integrate_velocity(cpu: &Cpu) -> Next {
    cpu.sync(0x0053FC)?;

    let object = cpu.a[0].long();
    let velocity_x = scaled_velocity(object_slot::VELOCITY_X.read(object));
    let velocity_y = scaled_velocity(object_slot::VELOCITY_Y.read(object));

    object_slot::POSITION_X.write(
        object,
        object_slot::POSITION_X
            .read(object)
            .wrapping_add(velocity_x),
    );
    let position_y = object_slot::POSITION_Y.read(object);
    let next_y = position_y.wrapping_add(velocity_y);
    object_slot::POSITION_Y.write(object, next_y);

    cpu.d[1].set_long(velocity_x);
    cpu.d[2].set_long(velocity_y);
    cpu.flags_add(position_y, velocity_y);
    cpu.charge(1008);
    cpu.rts()
}
