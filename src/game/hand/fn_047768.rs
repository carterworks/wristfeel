use crate::prelude::*;

pub fn gameplay_f_object_state_4_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x047768)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
