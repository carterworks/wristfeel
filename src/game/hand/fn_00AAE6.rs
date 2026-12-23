use crate::prelude::*;

const LOW_PLAYER_Y: i16 = 0x190;
const FALL_SPEED_CAP: u16 = 0xE00;
const OFFSET_STEP: u16 = 0x0C;
const OFFSET_WRAP_MASK: u16 = 0xFF;

pub fn vscroll_offset_enable_and_advance(cpu: &Cpu) -> Next {
    cpu.sync(0x00AAE6)?;

    VSCROLL_OFFSET_ENABLED.write(1);
    LEVEL_BOUND_Y_MAX.write(0);

    let player_y = player_object_layout::Y.read(PLAYER_OBJECT);
    cpu.d[0].set_word(player_y);
    cpu.charge(112 + 112 + 84 + 56);
    if (player_y as i16) < LOW_PLAYER_Y {
        LEVEL_BOUND_Y_MAX.write(FALL_SPEED_CAP);
        cpu.charge(56 + 112);
    } else {
        cpu.charge(70);
    }

    VSCROLL_OFFSET_STEP.write(OFFSET_STEP);
    let offset = VSCROLL_OFFSET.read();
    let step = VSCROLL_OFFSET_STEP.read();
    let sum = offset.wrapping_add(step);
    cpu.flags_add(offset, step);
    let wrapped = sum & OFFSET_WRAP_MASK;
    cpu.d[1].set_word(wrapped);
    VSCROLL_OFFSET.write(wrapped);
    cpu.flags_move(wrapped);

    cpu.charge(112 + 84 + 84 + 56 + 84 + 112);
    cpu.rts()
}
