use crate::prelude::*;

const LONGS_PER_HALF: u8 = 4;

fn copy_longs(cpu: &Cpu) {
    for _ in 0..LONGS_PER_HALF {
        let value = read_long(cpu.a[3].long());
        write_long(cpu.a[4].long(), value);
        cpu.a[3].advance(4);
        cpu.a[4].advance(4);
        cpu.flags_move(value);
    }
    cpu.charge(4 * 140);
}

pub fn copy_32_bytes_unrolled(cpu: &Cpu) -> Next {
    cpu.sync(0x006130)?;
    copy_longs(cpu);
    cpu.sync(0x006138)?;
    copy_longs(cpu);
    cpu.charge(112);
    cpu.rts()
}
