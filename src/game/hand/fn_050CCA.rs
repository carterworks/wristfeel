use crate::prelude::*;

pub fn gameplay_g_object_state_3_no_op_2(cpu: &Cpu) -> Next {
    cpu.sync(0x050CCA)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
