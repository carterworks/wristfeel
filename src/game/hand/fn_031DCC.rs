use crate::prelude::*;

pub fn gameplay_e_object_state_7_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x031DCC)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
