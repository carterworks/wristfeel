use crate::prelude::*;

const NORMAL_STEP: u32 = 0x4000;
const FAST_STAGE: u16 = 4;
const FAST_STEP: u32 = 0x12000;

pub fn scene_5_raise_shared_value(cpu: &Cpu) -> Next {
    cpu.sync(0x011F10)?;

    let stage = SCENE_5_STAGE.read();
    let mut step = NORMAL_STEP;
    cpu.charge(84 + 84 + 56);
    if stage == FAST_STAGE {
        step = FAST_STEP;
        cpu.charge(56 + 84);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_long(step);

    let row_offset = stage.wrapping_add(stage);
    let limit = read_word(SCENE_5_STAGE_LIMIT_TABLE.wrapping_add(sign_extended(row_offset)));
    let shared = read_word(GAMEPLAY_SHARED_VALUE.address);
    cpu.charge(28 + 98 + 84);
    if (limit as i16) <= shared as i16 {
        cpu.d[0].set_word(limit);
        cpu.flags_cmp(limit, shared);
        // X survives from doubling the stage: cmp leaves X alone.
        cpu.x.set(stage >> 15 != 0);
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let fixed = SCENE_5_SHARED_VALUE_FIXED.read();
    let raised = fixed.wrapping_add(step);
    SCENE_5_SHARED_VALUE_FIXED.write(raised);
    cpu.flags_add(fixed, step);
    let value = read_word(SCENE_5_SHARED_VALUE_FIXED.address);
    write_word(GAMEPLAY_SHARED_VALUE.address, value);

    cpu.d[0].set_word(value);
    cpu.flags_move(value);
    // X survives from the long add: the moves after it leave X alone.
    cpu.x.set(raised < step);
    cpu.charge(56 + 168 + 84 + 84 + 112);
    cpu.rts()
}
