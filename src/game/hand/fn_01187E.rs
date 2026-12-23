use crate::prelude::*;

const RISE_STEP: u32 = 0x10000;
const TOP_Y: u16 = 0x200;
const NEXT_STATE: u16 = 0x14;

pub fn scene_3_state_10_moving_y_down(cpu: &Cpu) -> Next {
    cpu.sync(0x01187E)?;

    let rise = SCENE_3_MOVING_Y_FIXED.read();
    let raised = rise.wrapping_add(RISE_STEP);
    SCENE_3_MOVING_Y_FIXED.write(raised);
    cpu.flags_add(rise, RISE_STEP);

    let mut y = read_word(SCENE_3_MOVING_Y_FIXED.address);
    cpu.charge(70 + 224 + 84 + 56 + 84 + 112);
    if (y as i16) < TOP_Y as i16 {
        cpu.charge(70);
    } else {
        y = TOP_Y;
        SCENE_3_STATE.write(NEXT_STATE);
        LEVEL_SCRIPT_FLAGS.write(0);
        cpu.charge(56 + 56 + 112 + 112);
    }

    cpu.d[0].set_word(y);
    write_word(GAMEPLAY_SHARED_VALUE.address, y);
    cpu.flags_move(y);

    cpu.rts()
}
