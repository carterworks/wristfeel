use crate::prelude::*;

const RISE_SPEED_FIXED: u32 = 0x18000;
const STATE_RISEN: u16 = 0x0C;

pub fn scene_3_raise_moving_y(cpu: &Cpu) -> Next {
    cpu.sync(0x01161A)?;

    let old_y_fixed = SCENE_3_MOVING_Y_FIXED.read();
    let y_fixed = old_y_fixed.wrapping_sub(RISE_SPEED_FIXED);
    SCENE_3_MOVING_Y_FIXED.write(y_fixed);
    cpu.x.set(old_y_fixed < RISE_SPEED_FIXED);

    let y = read_word(SCENE_3_MOVING_Y_FIXED.address);
    cpu.d[0].set_word(y);
    SCENE_3_MOVING_Y.write(y);

    let mut top: u16 = 0x240;
    cpu.charge(70 + 224 + 84 + 84 + 56 + 84);
    if SCENE_3_MOVED_ONCE.read() != 0 {
        top = 0x210;
        cpu.charge(56 + 56);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_word(top);

    cpu.flags_cmp(y, top);
    cpu.charge(28);
    if y as i16 > top as i16 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    SCENE_3_MOVING_STATE.write(STATE_RISEN);
    cpu.flags_move(STATE_RISEN);
    cpu.charge(56 + 112 + 112);
    cpu.rts()
}
