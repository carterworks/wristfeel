use crate::prelude::*;

pub fn sprite_dispatch_slot_10_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x01208A)?;

    cpu.charge(112);
    cpu.rts()
}
