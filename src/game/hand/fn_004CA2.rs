use crate::prelude::*;

pub fn decompressor_clear_save_flag(cpu: &Cpu) -> Next {
    cpu.sync(0x004CA2)?;
    DECOMPRESSOR_SAVE_FLAG.write(0);
    cpu.flags_move(0u8);
    cpu.charge(112);
    cpu.jump(DECOMPRESSOR_FINISH_WAIT, 0x004CA2)
}
