use crate::prelude::*;

pub fn gameplay_g_object_state_6_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x05069A)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
