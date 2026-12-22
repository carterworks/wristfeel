use crate::prelude::*;

const WINDOW_BITS: u32 = 0x10;

fn next_stream_byte(cpu: &Cpu) -> u8 {
    let value = read_byte(cpu.a[0].long());
    cpu.a[0].advance(1);
    value
}

pub fn bitstream_load(cpu: &Cpu) -> Next {
    cpu.sync(0x004A4E)?;

    let high = next_stream_byte(cpu);
    let low = next_stream_byte(cpu);
    // X keeps the last bit the asl.w #8 shifted out: bit 8 of d5 before the call.
    cpu.x.set(cpu.d[5].long() >> 8 & 1 != 0);
    cpu.d[5].set_word(u16::from(high) << 8 | u16::from(low));
    cpu.d[6].set_long(WINDOW_BITS);
    cpu.flags_move(WINDOW_BITS);

    cpu.charge(56 + 42 + 112 + 56 + 28 + 112);
    cpu.rts()
}
