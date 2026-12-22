use crate::prelude::*;

pub fn object_routine_slot_58_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x053544)?;
    cpu.charge(112);
    cpu.rts()
}
