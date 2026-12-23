use crate::prelude::*;

pub fn gameplay_b_effect_x_dispatch_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x011E66)?;

    cpu.charge(112);
    cpu.rts()
}
