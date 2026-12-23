use crate::prelude::*;

pub fn level_script_slot_0_camera_wait(cpu: &Cpu) -> Next {
    cpu.sync(0x00A1CE)?;
    cpu.charge(70);
    cpu.jump(LEVEL_SCRIPT_CAMERA_WAIT_LATCH_TEST, 0x00A1CE)
}
