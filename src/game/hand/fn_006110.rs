use crate::prelude::*;

const LONGS_TO_COPY: u16 = 8;

pub fn copy_32_bytes(cpu: &Cpu) -> Next {
    cpu.sync(0x006110)?;

    cpu.d[0].set_word(LONGS_TO_COPY - 1);
    cpu.flags_move(LONGS_TO_COPY - 1);
    cpu.charge(56);

    loop {
        cpu.sync(0x006114)?;

        let value = read_long(cpu.a[3].long());
        write_long(cpu.a[4].long(), value);
        cpu.a[3].advance(4);
        cpu.a[4].advance(4);
        let remaining = cpu.d[0].word().wrapping_sub(1);
        cpu.d[0].set_word(remaining);
        cpu.flags_move(value);
        if remaining == 0xFFFF {
            cpu.charge(140 + 98 + 112);
            break;
        }
        cpu.charge(140 + 70);
    }
    cpu.rts()
}
