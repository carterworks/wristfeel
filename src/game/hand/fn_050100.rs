use crate::prelude::*;

pub fn gameplay_g_object_state_3_no_op_1(cpu: &Cpu) -> Next {
    cpu.sync(0x050100)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
