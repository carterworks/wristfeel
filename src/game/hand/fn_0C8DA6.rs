use crate::prelude::*;

pub fn sound_pan_start_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x0C8DA6)?;
    cpu.charge(112);
    cpu.rts()
}
