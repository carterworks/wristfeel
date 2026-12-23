use crate::prelude::*;

pub fn level_graphics_offset_spans_decompress(cpu: &Cpu) -> Next {
    cpu.sync(0x0551FE)?;
    cpu.charge(84);
    cpu.jump(DECOMPRESSOR_TILE_SPANS, 0x0551FE)
}
