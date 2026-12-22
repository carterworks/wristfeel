use crate::prelude::*;

pub fn sound_pan_step_slot_1_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x0C8DC2)?;
    cpu.charge(112);
    cpu.rts()
}
