use crate::prelude::*;

pub fn level_scene_script_b_group_slot_0_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x00E8A2)?;
    cpu.charge(70);
    cpu.jump(LEVEL_SCENE_SCRIPT_NO_OP, 0x00E8A2)
}
