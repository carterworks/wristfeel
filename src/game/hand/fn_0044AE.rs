use crate::prelude::*;

pub fn vint_frame_callback_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x0044AE)?;
    cpu.charge(112);
    cpu.rts()
}
