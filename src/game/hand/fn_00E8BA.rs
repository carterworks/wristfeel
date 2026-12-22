use crate::prelude::*;

pub fn level_scene_script_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x00E8BA)?;
    cpu.charge(112);
    cpu.rts()
}
