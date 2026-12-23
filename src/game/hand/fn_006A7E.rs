use crate::prelude::*;

pub fn hud_flags_set(cpu: &Cpu) -> Next {
    cpu.sync(0x006A7E)?;

    HUD_REFRESH_REQUEST.write(1);
    HUD_REDRAW_FLAG.write(1);
    HUD_WRITE_ONLY_FLAG.write(1);
    cpu.flags_move(1u8);

    cpu.charge(4 * 112);
    cpu.rts()
}
