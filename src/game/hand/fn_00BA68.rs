use crate::prelude::*;

pub fn gameplay_a_level_effect_clear(cpu: &Cpu) -> Next {
    cpu.sync(0x00BA68)?;

    LEVEL_EFFECT_STATE.write(0);
    LEVEL_EFFECT_Y_VELOCITY.write(0);
    LEVEL_EFFECT_COUNTER.write(0);
    cpu.flags_move(0u16);

    cpu.charge(112 + 112 + 112 + 112);
    cpu.rts()
}
