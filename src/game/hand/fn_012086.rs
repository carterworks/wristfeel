use crate::prelude::*;

pub fn sprite_dispatch_slot_9_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x012086)?;

    cpu.charge(112);
    cpu.rts()
}
