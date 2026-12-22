use crate::prelude::*;

pub fn level_object_state_3_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x060AAE)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
