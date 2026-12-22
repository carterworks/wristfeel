use crate::prelude::*;

pub fn gameplay_e_object_substate_1_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x03CCA0)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
