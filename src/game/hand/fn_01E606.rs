use crate::prelude::*;

pub fn gameplay_c_object_state_above_4_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x01E606)?;

    cpu.charge(112);
    cpu.rts()
}
