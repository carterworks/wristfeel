use crate::prelude::*;

const LAST_STEP: u16 = 0x0F;

pub fn object_substate_clear_after_last_step(cpu: &Cpu) -> Next {
    cpu.sync(0x0344BA)?;

    let object = cpu.a[0].long();
    let step = level_object::STEP.read(object);
    if (step as i16) < LAST_STEP as i16 {
        cpu.flags_cmp(step, LAST_STEP);
        cpu.charge(112 + 70 + 112);
    } else {
        level_object::SUBSTATE.write(object, 0);
        cpu.flags_move(0u8);
        cpu.charge(112 + 56 + 112 + 112);
    }
    cpu.rts()
}
