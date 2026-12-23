use crate::prelude::*;

pub fn object_pointer_pair_byte1_dispatch_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x03DBA8)?;

    cpu.charge(112);
    cpu.rts()
}
