use crate::prelude::*;

pub fn script_object_update_mode_only(cpu: &Cpu) -> Next {
    cpu.sync(0x05584C)?;
    cpu.charge(70 + 70);
    cpu.jump(SCRIPT_OBJECT_MODE_STEP, 0x0558C2)
}
