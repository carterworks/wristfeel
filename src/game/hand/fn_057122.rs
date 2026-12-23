use crate::prelude::*;

const FULL_COUNT_1: u16 = 0x144;
const LONGS_MINUS_ONE: u16 = 0x50;
const EMPTY_PAIR: u32 = 0xFFFF_FFFF;

pub fn level_stream_buffers_fill(cpu: &Cpu) -> Next {
    cpu.sync(0x057122)?;

    LEVEL_STREAM_COUNT_0.write(0);
    LEVEL_STREAM_COUNT_1.write(FULL_COUNT_1);
    cpu.a[1].set_long(LEVEL_STREAM_BUFFER_0);
    cpu.a[2].set_long(LEVEL_STREAM_BUFFER_1);
    cpu.d[7].set_word(LONGS_MINUS_ONE);
    cpu.d[0].set_long(EMPTY_PAIR);
    cpu.flags_move(EMPTY_PAIR);
    cpu.charge(140 + 140 + 84 + 84 + 56 + 28);

    loop {
        cpu.sync(0x057144)?;
        write_long(cpu.a[1].long(), EMPTY_PAIR);
        cpu.a[1].advance(4);
        write_long(cpu.a[2].long(), EMPTY_PAIR);
        cpu.a[2].advance(4);
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(84 + 84 + 70);
    }

    cpu.charge(84 + 84 + 98 + 112);
    cpu.rts()
}
