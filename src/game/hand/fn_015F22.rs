use crate::prelude::*;

pub fn object_draw_hook_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x015F22)?;
    cpu.charge(112);
    cpu.rts()
}
