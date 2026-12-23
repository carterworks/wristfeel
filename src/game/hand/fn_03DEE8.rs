use crate::prelude::*;

pub fn object_pointer_pair_byte3_dispatch_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x03DEE8)?;

    cpu.charge(112);
    cpu.rts()
}
