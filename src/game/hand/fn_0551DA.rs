use crate::prelude::*;

pub fn level_graphics_offset_spans_slot_1(cpu: &Cpu) -> Next {
    cpu.sync(0x0551DA)?;
    cpu.charge(70);
    cpu.jump(LEVEL_GRAPHICS_OFFSET_SPANS_DECOMPRESS, 0x0551DA)
}
