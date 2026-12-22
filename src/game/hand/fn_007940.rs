use crate::prelude::*;

pub fn level_frame_phase_level_init(cpu: &Cpu) -> Next {
    cpu.sync(0x007940)?;
    cpu.charge(70);
    cpu.jump(LEVEL_INIT, 0x007940)
}
