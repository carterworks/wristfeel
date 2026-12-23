use crate::prelude::*;

pub fn object_dispatch_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x011636)?;

    cpu.charge(112);
    cpu.rts()
}
