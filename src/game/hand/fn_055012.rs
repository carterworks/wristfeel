use crate::prelude::*;

pub fn level_graphics_spans_slot_4(cpu: &Cpu) -> Next {
    cpu.sync(0x055012)?;
    cpu.charge(70);
    cpu.jump(LEVEL_GRAPHICS_SPANS_DECOMPRESS, 0x055012)
}
