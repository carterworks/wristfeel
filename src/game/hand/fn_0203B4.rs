use crate::prelude::*;

pub fn routine_34_init(cpu: &Cpu) -> Next {
    cpu.sync(0x0203B4)?;
    cpu.charge(70);
    cpu.jump(ROUTINE_34_INIT_OBJECT, 0x0203B4)
}
