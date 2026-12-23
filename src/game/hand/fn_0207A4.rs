use crate::prelude::*;

pub fn object_slot_clear_velocity(cpu: &Cpu) -> Next {
    cpu.sync(0x0207A4)?;

    let object = cpu.a[0].long();
    write_long(object_slot::VELOCITY_X.of(object), 0);
    cpu.flags_move(0u32);

    cpu.charge(70 + 168 + 112);
    cpu.rts()
}
