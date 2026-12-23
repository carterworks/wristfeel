use crate::prelude::*;

const PULL_SHIFT: u8 = 8;
const BRAKE_SHIFT: u8 = 2;

pub fn spring_velocity_step(cpu: &Cpu) -> Next {
    cpu.sync(0x03A20C)?;

    let target = cpu.d[4].word();
    let position = cpu.d[2].word();
    let velocity = cpu.d[3].word();
    let gap = target.wrapping_sub(position);

    if gap == 0 {
        cpu.d[6].set_long(0);
        cpu.flags_sub(target, position);
        cpu.charge(28 + 28 + 28 + 70 + 112);
        return cpu.rts();
    }

    let mut step = ((gap as i16 >> PULL_SHIFT) as u16).wrapping_neg();
    cpu.charge(28 + 28 + 28 + 56 + 42 + 112 + 28 + 28 + 28);
    let sign_test = step ^ velocity;
    let same_direction = sign_test & 0x8000 == 0;
    if same_direction {
        cpu.charge(70);
    } else {
        step <<= BRAKE_SHIFT;
        cpu.charge(56 + 42 + 28);
    }
    let moved = velocity.wrapping_add(step);

    cpu.d[6].set_long(u32::from(step));
    cpu.d[0].set_word(sign_test);
    cpu.d[3].set_word(moved);
    cpu.flags_add(velocity, step);

    cpu.charge(28 + 112);
    cpu.rts()
}
