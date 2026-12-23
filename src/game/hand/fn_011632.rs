use crate::prelude::*;

const REPEAT_MOVING_STATE: u16 = 4;
const FINISHED_STATE: u16 = 0x24;
const DONE: u8 = 1;
const FINAL_HEIGHT: u16 = 0x2A0;
const FINAL_HEIGHT_FIXED: u32 = 0x2A00000;

pub fn scene_3_repeat_or_finish(cpu: &Cpu) -> Next {
    cpu.sync(0x011632)?;

    let wait = read_word(SCENE_3_MOVING_Y_FIXED.address);
    cpu.flags_move(wait);
    if wait != 0 {
        cpu.charge(70 + 84 + 70 + 112);
        return cpu.rts();
    }

    SCENE_3_MOVING_STATE.write(REPEAT_MOVING_STATE);
    let repeats = SCENE_3_REPEAT_COUNT.read();
    let remaining = repeats.wrapping_sub(1);
    SCENE_3_REPEAT_COUNT.write(remaining);
    cpu.flags_sub(repeats, 1);
    if remaining != 0 {
        cpu.charge(70 + 84 + 56 + 112 + 112 + 70 + 112);
        return cpu.rts();
    }

    SCENE_3_MOVING_STATE.write(FINISHED_STATE);
    SCENE_3_DONE_FLAG.write(DONE);
    hint_trampoline_layout::TARGET.write(HINT_TRAMPOLINE, HINT_PALETTE_UPLOAD_ONESHOT);
    cpu.flags_move(HINT_PALETTE_UPLOAD_ONESHOT);
    cpu.charge(70 + 84 + 56 + 112 + 112 + 56 + 112 + 112 + 168);

    cpu.sync(0x01180C)?;
    VINT_FRAME_CALLBACK.write(SCENE_3_VINT_FRAME_CALLBACK);
    write_word(GAMEPLAY_SHARED_VALUE.address, FINAL_HEIGHT);
    GAMEPLAY_SHARED_COUNTER_1.write(FINAL_HEIGHT);
    SCENE_3_MOVING_Y_FIXED.write(FINAL_HEIGHT_FIXED);
    SCENE_3_STATE.write(FINISHED_STATE);
    cpu.flags_move(FINISHED_STATE);
    cpu.charge(168 + 112 + 112 + 168 + 112 + 112);
    cpu.rts()
}
