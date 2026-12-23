use crate::prelude::*;

pub fn decompressor_match_kind_flags_reload(cpu: &Cpu) -> Next {
    cpu.sync(0x004C58)?;
    let flags = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    cpu.d[0].set_byte(flags);
    cpu.flags_move(flags);
    cpu.charge(56);
    cpu.jump(DECOMPRESSOR_MATCH_KIND_FLAGS_COUNT_RESET, 0x004C58)
}
