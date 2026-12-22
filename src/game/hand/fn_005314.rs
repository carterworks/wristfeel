use crate::prelude::*;

const ANIMATION_ENDED_BIT: u8 = 0x04;

pub fn object_animation_restart(cpu: &Cpu) -> Next {
    cpu.sync(0x005314)?;

    let object = cpu.a[0].long();
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags & !ANIMATION_ENDED_BIT);
    object_slot::FRAME_INDEX.write(object, 0);
    object_slot::FRAME_TIMER.write(object, 0);
    cpu.flags_move(0u8);

    cpu.charge(140 + 112 + 112 + 112);
    cpu.rts()
}
