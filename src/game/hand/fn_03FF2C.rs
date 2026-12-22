use crate::prelude::*;

pub fn gameplay_e_object_state_23_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x03FF2C)?;

    cpu.charge(112);
    cpu.rts()
}
