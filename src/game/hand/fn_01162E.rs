use crate::prelude::*;

const MOVE_STEP_FIXED: u32 = 0x120000;
const BOTTOM_Y: u16 = 0x2B0;
const CAMERA_Y_EFFECT_BIT: u8 = 0x08;
const CAMERA_Y_EFFECT: u16 = 8;
const NEXT_MOVING_STATE: u16 = 0x20;
const WAIT_FRAMES: u16 = 0xB4;

pub fn scene_3_move_down_step(cpu: &Cpu) -> Next {
    cpu.sync(0x01162E)?;

    let moving_y = SCENE_3_MOVING_Y_FIXED.read();
    let moved_y = moving_y.wrapping_add(MOVE_STEP_FIXED);
    SCENE_3_MOVING_Y_FIXED.write(moved_y);
    cpu.flags_add(moving_y, MOVE_STEP_FIXED);
    let y = (moved_y >> 16) as u16;
    cpu.d[0].set_word(y);
    SCENE_3_MOVING_Y.write(y);
    cpu.flags_cmp(y, BOTTOM_Y);
    if (y as i16) < BOTTOM_Y as i16 {
        cpu.charge(70 + 224 + 84 + 84 + 56 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(70 + 224 + 84 + 84 + 56 + 56);

    cpu.sync(0x0117CC)?;
    SCENE_FLAGS.write(SCENE_FLAGS.read() | CAMERA_Y_EFFECT_BIT);
    CAMERA_Y_EFFECT_WORD.write(CAMERA_Y_EFFECT);
    SCENE_3_MOVING_STATE.write(NEXT_MOVING_STATE);
    write_word(SCENE_3_MOVING_Y_FIXED.address, WAIT_FRAMES);
    cpu.flags_move(WAIT_FRAMES);
    cpu.charge(140 + 112 + 112 + 112 + 112);
    cpu.rts()
}
