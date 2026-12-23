use crate::prelude::*;

pub fn object_dispatch_slot_0_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x011612)?;
    cpu.charge(70 + 112);
    cpu.rts()
}
