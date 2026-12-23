use crate::prelude::*;

pub fn level_stream_counts_reset(cpu: &Cpu) -> Next {
    cpu.sync(0x057004)?;

    LEVEL_STREAM_COUNT_0.write(0);
    LEVEL_STREAM_COUNT_1.write(0x0144);
    cpu.flags_move(0x0144_u16);

    cpu.charge(140 + 140 + 112);
    cpu.rts()
}
