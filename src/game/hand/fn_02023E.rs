use crate::prelude::*;

pub fn object_stop_motion(cpu: &Cpu) -> Next {
    cpu.sync(0x02023E)?;

    let object = cpu.a[0].long();
    // One long store clears velocity_x and velocity_y together.
    write_long(object_slot::VELOCITY_X.of(object), 0);
    level_object::X_FRACTION.write(object, 0);
    level_object::Y_FRACTION.write(object, 0);
    cpu.flags_move(0u16);

    cpu.charge(168 + 112 + 112 + 112);
    cpu.rts()
}
