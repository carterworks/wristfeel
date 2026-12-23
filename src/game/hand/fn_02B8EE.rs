use crate::prelude::*;

const FIRST_STAGES_LAST: u16 = 1;
const SHARED_Y_OFFSET: u16 = 0x20;
const CAMERA_Y_OFFSET: u16 = 0x60;

pub fn routine_5b8_set_y_for_stage_lower(cpu: &Cpu) -> Next {
    cpu.sync(0x02B8EE)?;

    let stage = ROUTINE_5B8_STAGE.read();
    cpu.flags_cmp(stage, FIRST_STAGES_LAST);
    let base;
    let offset = if stage as i16 > FIRST_STAGES_LAST as i16 {
        base = read_word(GAMEPLAY_SHARED_VALUE.address);
        cpu.charge(84 + 56 + 56 + 84 + 56 + 84 + 112);
        SHARED_Y_OFFSET
    } else {
        base = read_word(CAMERA_Y.address);
        cpu.charge(84 + 56 + 70 + 84 + 56 + 84 + 112);
        CAMERA_Y_OFFSET
    };
    let y = base.wrapping_add(offset);
    cpu.d[0].set_word(y);
    cpu.flags_add(base, offset);
    level_object::Y.write(cpu.a[0].long(), y);
    cpu.flags_move(y);
    cpu.rts()
}
