use crate::prelude::*;

pub fn gameplay_d_object_state_32_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x02F5B4)?;

    cpu.charge(112);
    cpu.rts()
}
