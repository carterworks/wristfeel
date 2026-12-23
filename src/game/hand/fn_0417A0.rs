use crate::prelude::*;

const TOUCH_BIT_6: u8 = 0x40;
const ALL_PHASE_BITS: u8 = 0x0F;

pub fn terrain_slope_class_1_countdown(cpu: &Cpu) -> Next {
    cpu.sync(0x0417A0)?;

    let object = cpu.a[0].long();
    let countdown = level_object::CONTACT_COUNTDOWN.read(object);
    let remaining = countdown.wrapping_sub(1);
    level_object::CONTACT_COUNTDOWN.write(object, remaining);
    cpu.flags_sub(countdown, 1);
    if countdown as i8 > 1 {
        cpu.charge(70 + 112 + 56 + 112);
        return cpu.rts();
    }

    level_object::CONTACT_COUNTDOWN.write(object, 0);
    level_object::PHASE.write(object, 0);
    if level_object::TOUCH_FLAGS.read(object) & TOUCH_BIT_6 == 0 {
        cpu.flags_move(0u8);
        cpu.charge(70 + 112 + 70 + 112 + 112 + 112 + 70 + 112);
        return cpu.rts();
    }

    level_object::PHASE.write(object, ALL_PHASE_BITS);
    cpu.flags_move(ALL_PHASE_BITS);
    cpu.charge(70 + 112 + 70 + 112 + 112 + 112 + 56 + 112 + 112);
    cpu.rts()
}
