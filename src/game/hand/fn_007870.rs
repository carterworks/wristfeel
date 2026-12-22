use crate::prelude::*;

pub fn game_mode_slot_14_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x007870)?;
    cpu.charge(112);
    cpu.rts()
}
