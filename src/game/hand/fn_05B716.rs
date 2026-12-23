use crate::prelude::*;

const NEXT_STATE_STEP: u8 = 4;

pub fn spawner_object_wait_trigger(cpu: &Cpu) -> Next {
    cpu.sync(0x05B716)?;

    let object = cpu.a[0].long();
    cpu.a[2].set_long(sign_extended(spawner_object::TRIGGER_POINTER.read(object)));
    let trigger = read_byte(cpu.a[2].long());
    if trigger == 0 {
        cpu.flags_move(trigger);
        cpu.charge(70 + 84 + 56 + 56 + 112);
        return cpu.rts();
    }

    let state = level_object::STATE.read(object);
    let next_state = state.wrapping_add(NEXT_STATE_STEP);
    level_object::STATE.write(object, next_state);
    cpu.flags_add(state, NEXT_STATE_STEP);
    spawner_object::SPAWN_COUNT.write(object, 0);
    spawner_object::SPAWN_DELAY.write(object, 0);
    cpu.flags_move(0u16);
    cpu.charge(70 + 84 + 56 + 70 + 112 + 112 + 112 + 112);
    cpu.rts()
}
