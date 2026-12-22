use crate::prelude::*;

const STATE_STEP: u8 = 8;
const DISMISS: u8 = 0xFF;
const DISMISS_FRAMES: u16 = 0x14;

pub fn level_scene_object_raise_dismiss_flag(cpu: &Cpu) -> Next {
    cpu.sync(0x05844E)?;

    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    write_byte(
        object_slot::STATE.of(object),
        state.wrapping_add(STATE_STEP),
    );
    LEVEL_SCENE_DISMISS_FLAG.write(DISMISS);
    timed_object_layout::COUNTDOWN.write(object, DISMISS_FRAMES);
    cpu.flags_move(DISMISS_FRAMES);
    // X survives from the state addq: the moves after it leave X alone.
    cpu.x.set(u16::from(state) + u16::from(STATE_STEP) > 0xFF);

    cpu.charge(70 + 112 + 112 + 112 + 112);
    cpu.rts()
}
