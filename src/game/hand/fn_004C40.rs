use crate::prelude::*;

const FLAG_BITS: u32 = 8;

pub fn decompressor_flag_count_start(cpu: &Cpu) -> Next {
    cpu.sync(0x004C40)?;
    cpu.d[1].set_long(FLAG_BITS);
    cpu.flags_move(FLAG_BITS);
    cpu.charge(28);
    cpu.jump(DECOMPRESSOR_LOOP_ENTER, 0x004C40)
}
