use crate::prelude::*;

pub fn intro_banner_slot_14_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x0131BA)?;
    cpu.charge(112);
    cpu.rts()
}
