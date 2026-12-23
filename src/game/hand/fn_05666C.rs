use crate::prelude::*;

pub fn level_scene_slot_1_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x05666C)?;
    cpu.charge(112);
    cpu.rts()
}
