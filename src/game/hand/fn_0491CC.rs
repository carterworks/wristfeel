use crate::prelude::*;

pub fn routine_1fc_draw(cpu: &Cpu) -> Next {
    cpu.sync(0x0491CC)?;
    cpu.charge(84);
    cpu.jump(OBJECT_DRAW_LIST_ADD, 0x0491CC)
}
