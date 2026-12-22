use crate::prelude::*;

pub fn decompressor_command_flags_reload(cpu: &Cpu) -> Next {
    cpu.sync(0x004C4A)?;
    let flags = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    cpu.d[0].set_byte(flags);
    cpu.flags_move(flags);
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_COMMAND_FLAGS_COUNT_RESET, 0x004C4A)
}
