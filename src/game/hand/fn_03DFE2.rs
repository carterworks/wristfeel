use crate::prelude::*;

pub fn gameplay_e_object_state_5_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x03DFE2)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
