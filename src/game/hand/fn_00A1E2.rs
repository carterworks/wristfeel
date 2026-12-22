use crate::prelude::*;

pub fn level_script_camera_wait_latch_test(cpu: &Cpu) -> Next {
    cpu.sync(0x00A1E2)?;
    let latch = LEVEL_EVENT_LATCH.read();
    cpu.flags_move(latch);
    cpu.charge(84);
    cpu.jump(LEVEL_SCRIPT_CAMERA_WAIT_LATCH_BRANCH, 0x00A1E2)
}
