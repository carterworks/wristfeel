use crate::prelude::*;

const FALL_STEP: u32 = 0x28000;
const TOP_Y: u16 = 0x100;
const NEXT_STATE: u16 = 0x0C;
const TOP_VIEW_ROW_SPEED_MASK: u16 = 7;
const SCENE_FLAG_BIT_3: u8 = 0x08;
const SCENE_FLAG_BIT_4: u8 = 0x10;

pub fn scene_3_state_8_moving_y_up(cpu: &Cpu) -> Next {
    cpu.sync(0x011876)?;

    PAD_OVERRIDE_FLAG.write(1);
    object_slot::VELOCITY_X.write(PLAYER_OBJECT, 0);
    let moving_y_fixed = SCENE_3_MOVING_Y_FIXED.read();
    let raised = moving_y_fixed.wrapping_sub(FALL_STEP);
    SCENE_3_MOVING_Y_FIXED.write(raised);
    // X is the borrow of subi.l; nothing after it in this function changes X.
    cpu.x.set(moving_y_fixed < FALL_STEP);

    let mut y = read_word(SCENE_3_MOVING_Y_FIXED.address);
    cpu.flags_cmp(y, TOP_Y);
    if y as i16 > TOP_Y as i16 {
        cpu.charge(70 + 112 + 112 + 224 + 84 + 56 + 70);
    } else {
        cpu.d[0].set_word(y);
        cpu.charge(70 + 112 + 112 + 224 + 84 + 56 + 56);

        cpu.sync(0x011936)?;
        y = TOP_Y;
        SCENE_3_STATE.write(NEXT_STATE);
        VIEW_ROW_SPEED_MASK.write(TOP_VIEW_ROW_SPEED_MASK);
        SCENE_FLAGS.write(SCENE_FLAGS.read() & !SCENE_FLAG_BIT_3);
        SCENE_FLAGS.write(SCENE_FLAGS.read() & !SCENE_FLAG_BIT_4);
        cpu.charge(56 + 112 + 112 + 140 + 140);
    }

    cpu.d[0].set_word(y);
    write_word(GAMEPLAY_SHARED_VALUE.address, y);
    cpu.flags_move(y);
    cpu.charge(84 + 112);
    cpu.rts()
}
