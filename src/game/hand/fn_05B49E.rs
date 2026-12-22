use crate::prelude::*;

pub fn level_zero_d4(cpu: &Cpu) -> Next {
    cpu.sync(0x05B49E)?;

    let zero: u32 = 0;
    cpu.d[4].set_long(zero);
    cpu.flags_move(zero);

    cpu.charge(70 + 28 + 112);
    cpu.rts()
}
