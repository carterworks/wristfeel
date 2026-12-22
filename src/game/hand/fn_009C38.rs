use crate::prelude::*;

pub fn level_spawn_slot_18_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x009C38)?;
    cpu.charge(112);
    cpu.rts()
}
