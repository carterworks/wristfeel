use crate::prelude::*;

pub fn scene_phase_advance(cpu: &Cpu) -> Next {
    cpu.sync(0x007950)?;

    let phase = SCENE_PHASE.read();
    let next_phase = phase.wrapping_add(1);
    SCENE_PHASE.write(next_phase);
    cpu.flags_add(phase, 1);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
