use crate::prelude::*;

pub fn gameplay_e_object_state_15_no_op_2(cpu: &Cpu) -> Next {
    cpu.sync(0x03B8CC)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
