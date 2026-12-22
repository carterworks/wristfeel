use crate::prelude::*;

pub fn level_spawn_state_clear(cpu: &Cpu) -> Next {
    cpu.sync(0x0596F8)?;

    LEVEL_SPAWN_STATE.write(0);
    cpu.flags_move(0u8);

    cpu.charge(112 + 112);
    cpu.rts()
}
