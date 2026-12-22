use crate::prelude::*;

pub fn scene_view_update_slot_0(cpu: &Cpu) -> Next {
    cpu.sync(0x01457A)?;
    cpu.charge(70);
    cpu.jump(SCENE_VIEW_UPDATE_SCENE_0, 0x01457A)
}
