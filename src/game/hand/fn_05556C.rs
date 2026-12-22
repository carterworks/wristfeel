use crate::prelude::*;

const LAST_COLOUR: u32 = 15;

pub fn palette_blend_one_line(cpu: &Cpu) -> Next {
    cpu.sync(0x05556C)?;
    cpu.d[7].set_long(LAST_COLOUR);
    cpu.flags_move(LAST_COLOUR);
    cpu.charge(28);
    cpu.jump(PALETTE_BLEND_COLORS, 0x05556C)
}
