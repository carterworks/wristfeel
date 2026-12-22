use crate::prelude::*;

pub fn decompressor_finish_wait(cpu: &Cpu) -> Next {
    cpu.sync(0x004CA6)?;
    cpu.charge(84);
    cpu.jump(DECOMPRESSOR_WAIT_STUB, 0x004CA6)
}
