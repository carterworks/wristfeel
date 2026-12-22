use crate::prelude::*;

const HIGHEST_FLASH_Y: u16 = 0x210;
const FRAME_PHASE_MASK: u16 = 0x03;
const UNUSED_PHASE: u16 = 3;
const UNUSED_PHASE_REPLACEMENT: u16 = 1;

pub fn scene_3_set_effect_step_byte_by_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x045F2E)?;

    cpu.charge(70 + 84);
    let moved_once = SCENE_3_MOVED_ONCE.read();
    cpu.flags_move(moved_once);
    if moved_once == 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let moving_y = SCENE_3_MOVING_Y.read();
    cpu.flags_cmp(moving_y, HIGHEST_FLASH_Y);
    cpu.charge(56 + 112);
    if moving_y as i16 > HIGHEST_FLASH_Y as i16 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let mut phase = FRAME_COUNTER.read() & FRAME_PHASE_MASK;
    cpu.flags_cmp(phase, UNUSED_PHASE);
    cpu.charge(56 + 84 + 56 + 56);
    if phase == UNUSED_PHASE {
        phase = UNUSED_PHASE_REPLACEMENT;
        cpu.flags_move(phase);
        cpu.charge(56 + 56);
    } else {
        cpu.charge(70);
    }
    cpu.d[0].set_word(phase);

    cpu.sync(0x045FE4)?;
    let step_bytes = short_address(EFFECT_STEP_BYTES.address);
    cpu.a[1].set_long(step_bytes);
    write_long(step_bytes, 0);
    write_byte(step_bytes.wrapping_add(u32::from(phase)), 1);
    cpu.flags_move(1u8);
    cpu.charge(56 + 140 + 126 + 112);
    cpu.rts()
}
