use crate::prelude::*;

pub fn level_scene_frame_phase_14_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x054A52)?;

    cpu.charge(112);
    cpu.rts()
}
