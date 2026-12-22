use crate::prelude::*;

const ROW_STEP: u16 = 0x0400;

pub fn level_hud_tile_row_advance_1(cpu: &Cpu) -> Next {
    cpu.sync(0x057230)?;

    cpu.a[1].set_long(short_address(HUD_TILE_COORD.address));
    let row = HUD_TILE_ROW.read();
    let advanced = row.wrapping_add(ROW_STEP);
    cpu.d[0].set_word(advanced);
    cpu.flags_add(row, ROW_STEP);

    if (advanced as i16) < 0 {
        cpu.charge(56 + 84 + 56 + 70 + 112);
    } else {
        HUD_TILE_ROW.write(advanced);
        // move.w sets N, Z, V and C but keeps the X of the addi.w.
        cpu.flags_move(advanced);
        cpu.charge(56 + 84 + 56 + 56 + 84 + 112);
    }
    cpu.rts()
}
