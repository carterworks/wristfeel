use crate::prelude::*;

const STEP: u8 = 6;
const FACING_BIT: u8 = 0x01;

fn negate_step(cpu: &Cpu) {
    let negated = STEP.wrapping_neg();
    cpu.d[0].set_long(u32::from(negated));
    cpu.flags_sub(0, STEP);
}

pub fn object_step_against_motion(cpu: &Cpu) -> Next {
    cpu.sync(0x015FC8)?;

    cpu.d[0].set_long(u32::from(STEP));
    let velocity = object_slot::VELOCITY_X.read(cpu.a[0].long());
    cpu.flags_move(velocity);

    if velocity & 0x8000 != 0 {
        cpu.charge(28 + 84 + 56 + 70 + 112);
        return cpu.rts();
    }
    if velocity != 0 {
        negate_step(cpu);
        cpu.charge(28 + 84 + 56 + 56 + 28 + 112);
        return cpu.rts();
    }

    let facing = object_slot::FACING.read(cpu.a[0].long());
    if facing & FACING_BIT != 0 {
        cpu.z.set(false);
        cpu.charge(28 + 84 + 70 + 112 + 70 + 112);
        return cpu.rts();
    }
    negate_step(cpu);
    cpu.charge(28 + 84 + 70 + 112 + 56 + 28 + 112);
    cpu.rts()
}
