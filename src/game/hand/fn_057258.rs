use crate::prelude::*;

pub fn level_hud_tile_row_update(cpu: &Cpu) -> Next {
    cpu.sync(0x057258)?;

    cpu.a[1].set_long(short_address(HUD_TILE_COORD.address));
    let row = HUD_TILE_ROW.read();
    let updated = row.wrapping_sub(0x100);
    cpu.d[0].set_word(updated);

    if (updated as i16) <= 0x1000 {
        cpu.flags_cmp(updated, 0x1000);
        // X survives from the subi.w because cmp.w does not set it.
        cpu.x.set(row < 0x100);
        cpu.charge(56 + 84 + 56 + 56 + 70 + 112);
    } else {
        HUD_TILE_ROW.write(updated);
        cpu.flags_move(updated);
        // X survives from the subi.w because move.w does not set it.
        cpu.x.set(row < 0x100);
        cpu.charge(56 + 84 + 56 + 56 + 56 + 84 + 112);
    }
    cpu.rts()
}
