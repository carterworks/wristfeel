use crate::prelude::*;

pub fn level_graphics_spans_slot_0(cpu: &Cpu) -> Next {
    cpu.sync(0x055002)?;
    cpu.charge(70);
    cpu.jump(LEVEL_GRAPHICS_SPANS_DECOMPRESS, 0x055002)
}
