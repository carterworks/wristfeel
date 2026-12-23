use crate::prelude::*;

pub fn decompressor_resume(cpu: &Cpu) -> Next {
    cpu.sync(0x004C3E)?;
    let flags = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    cpu.d[0].set_byte(flags);
    cpu.flags_move(flags);
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_FLAG_COUNT_START, 0x004C3E)
}
