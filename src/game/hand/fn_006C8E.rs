use crate::prelude::*;

pub fn decompressor_resume_saved_pc(cpu: &Cpu) -> Next {
    cpu.sync(0x006C8E)?;
    let saved_pc = cpu.a[3].long() & 0xFFFFFF;
    cpu.charge(56);
    cpu.jump(saved_pc, 0x006C8E)
}
