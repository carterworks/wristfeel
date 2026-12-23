use crate::prelude::*;

pub fn level_object_slot_36_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x05C3F6)?;
    cpu.charge(112);
    cpu.rts()
}
