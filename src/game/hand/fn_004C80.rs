use crate::prelude::*;

pub fn decompressor_match_source_offset(cpu: &Cpu) -> Next {
    cpu.sync(0x004C80)?;
    cpu.a[2].advance(cpu.d[2].long());
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_MATCH_COPY_BYTE, 0x004C80)
}
