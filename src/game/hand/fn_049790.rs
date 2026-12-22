use crate::prelude::*;

pub fn gameplay_f_object_state_2_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x049790)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
