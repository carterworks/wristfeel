use crate::prelude::*;

pub fn gameplay_d_caller_exit_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x023098)?;

    cpu.charge(112);
    cpu.rts()
}
