use crate::prelude::*;

const NEGATIVE_DISTANCE_FILL: u32 = 0xFFFF_FFFF;

pub fn decompressor_match_offset_preset(cpu: &Cpu) -> Next {
    cpu.sync(0x004C52)?;
    cpu.d[2].set_long(NEGATIVE_DISTANCE_FILL);
    cpu.flags_move(NEGATIVE_DISTANCE_FILL);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_MATCH_KIND_BIT_COUNT, 0x004C52)
}
