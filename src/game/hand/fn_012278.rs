use crate::prelude::*;

const GAMEPLAY_B_PHASE_FIVE: u8 = 5;

pub fn gameplay_b_set_phase_5(cpu: &Cpu) -> Next {
    cpu.sync(0x012278)?;

    GAMEPLAY_B_PHASE.write(GAMEPLAY_B_PHASE_FIVE);
    cpu.flags_move(GAMEPLAY_B_PHASE_FIVE);

    cpu.charge(112 + 112);
    cpu.rts()
}
