use crate::prelude::*;

pub fn gameplay_c_object_state_6_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x01E960)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
