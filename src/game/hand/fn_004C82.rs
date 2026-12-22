use crate::prelude::*;

pub fn decompressor_match_copy_byte(cpu: &Cpu) -> Next {
    cpu.sync(0x004C82)?;
    let earlier = read_byte(cpu.a[2].long());
    cpu.a[2].advance(1);
    write_byte(cpu.a[1].long(), earlier);
    cpu.a[1].advance(1);
    cpu.flags_move(earlier);
    cpu.charge(84);
    cpu.jump(DECOMPRESSOR_MATCH_COPY_COUNT, 0x004C82)
}
