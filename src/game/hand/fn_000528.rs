use crate::prelude::*;

pub fn shared_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x000528)?;
    cpu.charge(112);
    cpu.rts()
}
