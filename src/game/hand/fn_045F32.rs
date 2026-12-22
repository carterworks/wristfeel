use crate::prelude::*;

pub fn gameplay_f_clear_effect_step_bytes(cpu: &Cpu) -> Next {
    cpu.sync(0x045F32)?;

    EFFECT_STEP_BYTES.write(0);
    cpu.flags_move(0u32);

    cpu.charge(70 + 168 + 112);
    cpu.rts()
}
