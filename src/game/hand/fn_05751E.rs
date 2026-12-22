use crate::prelude::*;

pub fn level_object_step_offset_clear(cpu: &Cpu) -> Next {
    cpu.sync(0x05751E)?;

    object_slot::STEP_OFFSET.write(cpu.a[0].long(), 0);
    cpu.flags_move(0u16);

    cpu.charge(112 + 112);
    cpu.rts()
}
