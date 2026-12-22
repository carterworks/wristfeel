use crate::prelude::*;

const BASE_SPEED: u16 = 0xFFE0;
const NO_SHIFT: u16 = 0;
const SPEED_STEP: u16 = 0xFFFF;

pub fn level_scene_2_ramp_scroll_setup(cpu: &Cpu) -> Next {
    cpu.sync(0x05666E)?;

    RAMP_SCROLL_BASE_SPEED.write(BASE_SPEED);
    RAMP_SCROLL_SHIFT.write(NO_SHIFT);
    RAMP_SCROLL_SPEED_STEP.write(SPEED_STEP);
    cpu.flags_move(SPEED_STEP);

    cpu.charge(112 + 112 + 112 + 112);
    cpu.rts()
}
