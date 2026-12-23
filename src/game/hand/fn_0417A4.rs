use crate::prelude::*;

pub fn terrain_slope_class_2_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x0417A4)?;

    cpu.charge(70 + 4 * 28 + 112);
    cpu.rts()
}
