use crate::prelude::*;

pub fn script_object_mode_accelerate(cpu: &Cpu) -> Next {
    cpu.sync(0x055CC2)?;
    cpu.charge(70);
    cpu.jump(OBJECT_ACCELERATE_AND_MOVE, 0x055CC2)
}
