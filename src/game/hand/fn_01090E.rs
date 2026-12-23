use crate::prelude::*;

pub fn intro_banner_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x01090E)?;
    cpu.charge(112);
    cpu.rts()
}
