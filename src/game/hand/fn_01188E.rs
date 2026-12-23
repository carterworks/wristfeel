use crate::prelude::*;

const RISE_STEP_FIXED: u32 = 0x20000;
const RISE_LIMIT: u16 = 0x2A0;
const FINISHED_STATE: u16 = 0x24;

pub fn scene_3_rise_step(cpu: &Cpu) -> Next {
    cpu.sync(0x01188E)?;

    let rise = SCENE_3_MOVING_Y_FIXED.read();
    let next_rise = rise.wrapping_add(RISE_STEP_FIXED);
    SCENE_3_MOVING_Y_FIXED.write(next_rise);
    cpu.flags_add(rise, RISE_STEP_FIXED);

    let mut height = (next_rise >> 16) as u16;
    cpu.charge(70 + 224 + 84 + 56);
    if (height as i16) < RISE_LIMIT as i16 {
        cpu.charge(70);
    } else {
        height = RISE_LIMIT;
        SCENE_3_STATE.write(FINISHED_STATE);
        cpu.charge(56 + 56 + 112);
    }
    cpu.d[0].set_word(height);
    write_word(GAMEPLAY_SHARED_VALUE.address, height);
    cpu.flags_move(height);
    cpu.charge(84 + 112);
    cpu.rts()
}
