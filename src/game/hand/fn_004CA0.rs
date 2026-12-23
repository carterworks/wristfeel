use crate::prelude::*;

pub fn decompressor_long_length_read_done(cpu: &Cpu) -> Next {
    cpu.sync(0x004CA0)?;
    cpu.charge(70);
    cpu.jump(DECOMPRESSOR_MATCH_SOURCE_START, 0x004CA0)
}
