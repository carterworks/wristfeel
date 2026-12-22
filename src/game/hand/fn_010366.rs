use crate::prelude::*;

const ENTERED_STATE: u8 = 8;

pub fn level_object_enter_state_8_reload_countdown(cpu: &Cpu) -> Next {
    cpu.sync(0x010366)?;

    let object = cpu.a[0].long();
    level_object::STATE.write(object, ENTERED_STATE);
    let reload = object_slot::COUNTDOWN_RELOAD.read(object);
    object_slot::COUNTDOWN.write(object, reload);
    cpu.flags_move(reload);

    cpu.charge(70 + 112 + 140 + 112);
    cpu.rts()
}
