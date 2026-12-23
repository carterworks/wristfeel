use crate::prelude::*;

const FILL_ZERO: u32 = 0;

pub fn vdp_fill_rect_zero(cpu: &Cpu) -> Next {
    cpu.sync(0x0048B6)?;
    cpu.d[1].set_long(FILL_ZERO);
    cpu.flags_move(FILL_ZERO);
    cpu.charge(28);
    cpu.jump(VDP_FILL_RECT, 0x0048B6)
}
