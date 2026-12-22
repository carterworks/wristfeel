use crate::prelude::*;

pub fn gameplay_f_set_effect_step_bytes_02020200(cpu: &Cpu) -> Next {
    cpu.sync(0x045F3A)?;

    let step_bytes: u32 = 0x0202_0200;
    EFFECT_STEP_BYTES.write(step_bytes);
    cpu.flags_move(step_bytes);

    cpu.charge(70 + 168 + 112);
    cpu.rts()
}
