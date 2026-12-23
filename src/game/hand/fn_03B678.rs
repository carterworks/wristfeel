use crate::prelude::*;

pub fn gameplay_e_object_state_15_no_op_1(cpu: &Cpu) -> Next {
    cpu.sync(0x03B678)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
