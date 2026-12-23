use crate::prelude::*;

pub fn gameplay_e_object_substate_3_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x03D664)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
