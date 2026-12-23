use crate::prelude::*;

const LIMIT_X_MIN_BASE: u16 = 0x0848;
const LIMIT_X_MIN_RAISED: u16 = 0x08A8;
const PLAYER_Y_SPLIT: u16 = 0x0180;

pub fn gameplay_b_set_object_limit_x_min_848_by_player_y(cpu: &Cpu) -> Next {
    cpu.sync(0x012BFE)?;

    OBJECT_LIMIT_X_MIN.write(LIMIT_X_MIN_BASE);
    let player_y = player_object_layout::Y.read(PLAYER_OBJECT);

    if (player_y as i16) <= PLAYER_Y_SPLIT as i16 {
        cpu.flags_cmp(player_y, PLAYER_Y_SPLIT);
        cpu.charge(70 + 112 + 112 + 70 + 112);
    } else {
        OBJECT_LIMIT_X_MIN.write(LIMIT_X_MIN_RAISED);
        cpu.flags_move(LIMIT_X_MIN_RAISED);
        cpu.charge(70 + 112 + 112 + 56 + 112 + 112);
    }
    cpu.rts()
}
