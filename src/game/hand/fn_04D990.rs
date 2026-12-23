use crate::prelude::*;

const COORD_STEP: u16 = 8;
const TILE_ROW_HEIGHT: u32 = 0x18;
const STATE_COUNTDOWN_DONE: u8 = 0x34;

pub fn hud_tile_coord_step_down_until_countdown(cpu: &Cpu) -> Next {
    cpu.sync(0x04D990)?;

    let old_coord = HUD_TILE_COORD.read();
    let coord = old_coord.wrapping_sub(COORD_STEP);
    HUD_TILE_COORD.write(coord);
    let distance = coord.wrapping_neg();
    cpu.d[0].set_word(distance);
    cpu.flags_sub(0, coord);
    cpu.charge(70 + 84 + 28 + 84 + 28);
    cpu.sync(0x04DFBC)?;

    let dividend = cpu.d[0].long();
    let divide = divu_cycles(dividend, TILE_ROW_HEIGHT as u16);
    let row = dividend / TILE_ROW_HEIGHT;
    if row <= 0xFFFF {
        cpu.d[0].set_long(row | (dividend % TILE_ROW_HEIGHT) << 16);
        cpu.flags_move(row as u16);
        cpu.refresh_skip(7 * divide);
    } else {
        cpu.v.set(true);
    }
    cpu.charge(28 + 7 * divide);
    cpu.sync(0x04DFC0)?;

    let stored_row = cpu.d[0].word();
    HUD_TILE_ROW.write(stored_row);
    HUD_TILE_ROW_SHADOW.write(stored_row);

    let countdown = timed_object_layout::COUNTDOWN.read(cpu.a[0].long());
    let remaining = countdown.wrapping_sub(1);
    timed_object_layout::COUNTDOWN.write(cpu.a[0].long(), remaining);
    cpu.flags_sub(countdown, 1);
    cpu.charge(84 + 84 + 112);
    if remaining as i16 >= 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    level_object::STATE.write(cpu.a[0].long(), STATE_COUNTDOWN_DONE);
    cpu.flags_move(STATE_COUNTDOWN_DONE);
    cpu.charge(56 + 112 + 112);
    cpu.rts()
}
