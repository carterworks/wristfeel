use crate::prelude::*;

const STEP_LIMIT: u16 = 8;
const NEXT_SUBPHASE: u8 = 4;

pub fn level_object_subphase_4_after_step_8(cpu: &Cpu) -> Next {
    cpu.sync(0x02841A)?;

    let object = cpu.a[0].long();
    let step = level_object::STEP.read(object);
    if (step as i16) < STEP_LIMIT as i16 {
        cpu.flags_cmp(step, STEP_LIMIT);
        cpu.charge(70 + 112 + 70 + 112);
    } else {
        level_object::SUBPHASE.write(object, NEXT_SUBPHASE);
        cpu.flags_move(NEXT_SUBPHASE);
        cpu.charge(70 + 112 + 56 + 112 + 112);
    }
    cpu.rts()
}
