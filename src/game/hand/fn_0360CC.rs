use crate::prelude::*;

pub fn gameplay_e_object_state_12_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x0360CC)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
