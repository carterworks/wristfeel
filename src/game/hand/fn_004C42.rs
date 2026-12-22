use crate::prelude::*;

pub fn decompressor_loop_enter(cpu: &Cpu) -> Next {
    cpu.sync(0x004C42)?;
    cpu.charge(70);
    cpu.jump(DECOMPRESSOR_COMMAND_BIT_COUNT, 0x004C42)
}
