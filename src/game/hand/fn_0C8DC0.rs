use crate::prelude::*;

pub fn sound_pan_step_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x0C8DC0)?;
    cpu.charge(112);
    cpu.rts()
}
