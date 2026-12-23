use crate::prelude::*;

const COUNTDOWN_STARTED_BIT: u8 = 0x80;
const HIDDEN_BIT: u8 = 0x02;
const END_COUNTDOWN_FRAMES: u16 = 0x78;
const LEVEL_END_LEAVE: u8 = 2;

pub fn level_end_countdown_step(cpu: &Cpu) -> Next {
    cpu.sync(0x0191F4)?;

    let object = cpu.a[0].long();
    cpu.charge(70 + 140);
    let substate = level_object::SUBSTATE.read(object);
    level_object::SUBSTATE.write(object, substate | COUNTDOWN_STARTED_BIT);
    if substate & COUNTDOWN_STARTED_BIT != 0 {
        cpu.charge(70);
    } else {
        level_object::FLAGS.write(object, level_object::FLAGS.read(object) | HIDDEN_BIT);
        level_object::END_COUNTDOWN.write(object, END_COUNTDOWN_FRAMES);
        cpu.charge(56 + 140 + 112);
    }

    let countdown = level_object::END_COUNTDOWN.read(object);
    let remaining = countdown.wrapping_sub(1);
    level_object::END_COUNTDOWN.write(object, remaining);
    cpu.flags_sub(countdown, 1);
    cpu.charge(112);
    if remaining != 0 {
        cpu.charge(70);
    } else {
        LEVEL_END_STATE.write(LEVEL_END_LEAVE);
        cpu.flags_move(LEVEL_END_LEAVE);
        cpu.charge(56 + 140);
    }
    cpu.charge(112);
    cpu.rts()
}
