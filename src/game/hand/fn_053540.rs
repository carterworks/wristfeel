use crate::prelude::*;

pub fn object_routine_slot_56_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x053540)?;
    cpu.charge(112);
    cpu.rts()
}
