use crate::prelude::*;

const TRIGGER_X: u16 = 0x60;
const STATE_STEP: u8 = 4;
const WAIT_FRAMES: u16 = 0x78;
const HELD_CONTROL_MODE: u8 = 1;

pub fn level_object_start_wait_when_player_past_60(cpu: &Cpu) -> Next {
    cpu.sync(0x04D958)?;

    let player_x = player_object_layout::X.read(PLAYER_OBJECT);

    if (player_x as i16) < TRIGGER_X as i16 {
        cpu.flags_cmp(player_x, TRIGGER_X);
        cpu.charge(70 + 112 + 70 + 112);
        return cpu.rts();
    }

    let object = cpu.a[0].long();
    let state = level_object::STATE.read(object);
    let advanced = state.wrapping_add(STATE_STEP);
    level_object::STATE.write(object, advanced);
    timed_object_layout::COUNTDOWN.write(object, WAIT_FRAMES);
    PLAYER_CONTROL_MODE.write(HELD_CONTROL_MODE);

    cpu.flags_move(HELD_CONTROL_MODE);
    // X keeps the carry of the state step: the stores after it leave X alone.
    cpu.x.set(advanced < state);

    cpu.charge(70 + 112 + 56 + 112 + 112 + 112 + 112);
    cpu.rts()
}
