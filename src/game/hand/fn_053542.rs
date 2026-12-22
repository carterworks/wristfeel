use crate::prelude::*;

pub fn object_routine_slot_57_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x053542)?;
    cpu.charge(112);
    cpu.rts()
}
