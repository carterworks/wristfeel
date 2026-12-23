use crate::prelude::*;

pub fn level_scroll_effect_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x00BD70)?;

    cpu.charge(112);
    cpu.rts()
}
