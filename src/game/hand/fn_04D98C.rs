use crate::prelude::*;

const COORD_STEP: u16 = 8;
const TILE_ROW_HEIGHT: u32 = 0x18;
const CURRENT_OBJECT_READY_STATE: u8 = 6;
const WAIT_FRAMES: u16 = 0x3C;
const STATE_STEP: u8 = 4;
const ROW_PENDING: u16 = 0xFFFF;

pub fn hud_tile_coord_step_up_or_finish(cpu: &Cpu) -> Next {
    cpu.sync(0x04D98C)?;

    let pending = HUD_ROW_PENDING.read();
    cpu.flags_move(pending);
    if (pending as i16) < 0 {
        // movea.w sign-extends the stored word address, so a1 carries the high byte.
        cpu.a[1].set_long(sign_extended(CURRENT_OBJECT.read()));
        let state = level_object::STATE.read(cpu.a[1].long());
        cpu.d[0].set_byte(state);
        cpu.flags_cmp(state, CURRENT_OBJECT_READY_STATE);
        cpu.charge(70 + 84 + 56 + 84 + 84 + 56);
        if state != CURRENT_OBJECT_READY_STATE {
            cpu.charge(70 + 112);
            return cpu.rts();
        }
        HUD_ROW_PENDING.write(0);
        timed_object_layout::COUNTDOWN.write(cpu.a[0].long(), WAIT_FRAMES);
        let own_state = level_object::STATE.read(cpu.a[0].long());
        let next_state = own_state.wrapping_add(STATE_STEP);
        level_object::STATE.write(cpu.a[0].long(), next_state);
        cpu.flags_add(own_state, STATE_STEP);
        cpu.charge(56 + 112 + 112 + 112 + 112);
        return cpu.rts();
    }

    let old_coord = HUD_TILE_COORD.read();
    let coord = old_coord.wrapping_add(COORD_STEP);
    cpu.d[0].set_word(coord);
    cpu.flags_add(old_coord, COORD_STEP);
    if coord as i16 >= 0 {
        HUD_TILE_COORD.write(0);
        HUD_TILE_ROW.write(0);
        HUD_TILE_ROW_SHADOW.write(0);
        HUD_ROW_PENDING.write(ROW_PENDING);
        cpu.flags_move(ROW_PENDING);
        cpu.charge(70 + 84 + 70 + 84 + 28 + 70 + 112 + 112 + 112 + 112 + 112);
        return cpu.rts();
    }
    cpu.charge(70 + 84 + 70 + 84 + 28 + 56);

    cpu.sync(0x04DF82)?;
    HUD_TILE_COORD.write(coord);
    let distance = coord.wrapping_neg();
    cpu.d[0].set_word(distance);
    cpu.flags_sub(0, coord);
    let dividend = cpu.d[0].long();
    let divide = divu_cycles(dividend, TILE_ROW_HEIGHT as u16);
    let row = dividend / TILE_ROW_HEIGHT;
    if row <= 0xFFFF {
        cpu.d[0].set_long(row | (dividend % TILE_ROW_HEIGHT) << 16);
        cpu.flags_move(row as u16);
        cpu.refresh_skip(84 + 28 + 7 * divide);
    } else {
        cpu.v.set(true);
    }
    cpu.charge(84 + 28 + 28 + 7 * divide);

    cpu.sync(0x04DF8C)?;
    let stored_row = cpu.d[0].word();
    HUD_TILE_ROW.write(stored_row);
    HUD_TILE_ROW_SHADOW.write(stored_row);
    cpu.flags_move(stored_row);
    cpu.charge(84 + 84 + 112);
    cpu.rts()
}
