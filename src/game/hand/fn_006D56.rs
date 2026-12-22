use crate::prelude::*;

pub fn level_setup_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x006D56)?;
    cpu.charge(112);
    cpu.rts()
}
