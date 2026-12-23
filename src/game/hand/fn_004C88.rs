use crate::prelude::*;

pub fn decompressor_match_done(cpu: &Cpu) -> Next {
    cpu.sync(0x004C88)?;
    cpu.charge(70);
    cpu.jump(DECOMPRESSOR_COMMAND_BIT_COUNT, 0x004C88)
}
