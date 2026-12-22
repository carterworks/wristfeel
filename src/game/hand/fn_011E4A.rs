use crate::prelude::*;

const SWEEP_STEP: u32 = 0x2000;
const SWEEP_LOW_LIMIT: u16 = 0x90;
const SWEEP_HIGH_LIMIT: u16 = 0x150;
const DIRECTION_BIT: u8 = 0x01;

pub fn effect_x_sweep(cpu: &Cpu) -> Next {
    cpu.sync(0x011E4A)?;

    let mut step = SWEEP_STEP;
    let direction = LEVEL_EFFECT_TOGGLE.read();
    cpu.flags_move(direction);
    if direction != 0 {
        step = SWEEP_STEP.wrapping_neg();
        cpu.flags_sub(0, SWEEP_STEP);
        cpu.charge(70 + 84 + 84 + 56 + 42);
    } else {
        cpu.charge(70 + 84 + 84 + 70);
    }
    cpu.d[3].set_long(step);

    cpu.sync(0x011EB0)?;
    let x_fixed = read_long(EFFECT_X_FIXED.address);
    let moved = x_fixed.wrapping_add(step);
    write_long(EFFECT_X_FIXED.address, moved);
    cpu.flags_add(x_fixed, step);
    let x_high_word = EFFECT_X_FIXED.read();
    cpu.d[0].set_word(x_high_word);
    write_word(GAMEPLAY_SHARED_VALUE.address, x_high_word);
    cpu.charge(168 + 84 + 84 + 56);

    let mut outside = true;
    cpu.flags_cmp(x_high_word, SWEEP_LOW_LIMIT);
    if (x_high_word as i16) < SWEEP_LOW_LIMIT as i16 {
        cpu.charge(70);
    } else {
        cpu.flags_cmp(x_high_word, SWEEP_HIGH_LIMIT);
        cpu.charge(56 + 56);
        if x_high_word as i16 > SWEEP_HIGH_LIMIT as i16 {
            cpu.charge(70);
        } else {
            cpu.charge(56);
            outside = false;
        }
    }
    if outside {
        let toggle = LEVEL_EFFECT_TOGGLE.read();
        cpu.z.set(toggle & DIRECTION_BIT == 0);
        LEVEL_EFFECT_TOGGLE.write(toggle ^ DIRECTION_BIT);
        cpu.charge(140);
    }
    cpu.charge(112);
    cpu.rts()
}
