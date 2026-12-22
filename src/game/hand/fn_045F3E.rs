use crate::prelude::*;

pub fn gameplay_f_object_x_fixed_dispatch_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x045F3E)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
