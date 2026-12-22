use crate::prelude::*;

pub fn level_graphics_spans_slot_3(cpu: &Cpu) -> Next {
    cpu.sync(0x05500E)?;
    cpu.charge(70);
    cpu.jump(LEVEL_GRAPHICS_SPANS_DECOMPRESS, 0x05500E)
}
