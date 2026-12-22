use crate::prelude::*;

pub fn decompressor_match_source_start(cpu: &Cpu) -> Next {
    cpu.sync(0x004C7E)?;
    cpu.a[2].set_long(cpu.a[1].long());
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_MATCH_SOURCE_OFFSET, 0x004C7E)
}
