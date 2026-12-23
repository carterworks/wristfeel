use crate::prelude::*;

pub fn gameplay_d_object_state_13_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x021F26)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
