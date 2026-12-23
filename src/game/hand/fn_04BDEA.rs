use crate::prelude::*;

pub fn gameplay_f_object_state_3_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x04BDEA)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
