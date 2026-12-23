use crate::prelude::*;

pub fn scene_3_effects_reset(cpu: &Cpu) -> Next {
    cpu.sync(0x045F46)?;

    EFFECT_STEP_BYTES.write(0x0303_0300);
    SCENE_3_SPAWNED_FLAGS.write(0);
    SCENE_3_EFFECT_STEP.write(0);
    cpu.flags_move(0u16);

    cpu.charge(168 + 168 + 112 + 112);
    cpu.rts()
}
