use crate::prelude::*;

pub fn z80_reset_delay(cpu: &Cpu) -> Next {
    cpu.sync(0x006418)?;
    cpu.charge(112);
    cpu.rts()
}
