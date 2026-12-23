use crate::prelude::*;

pub fn object_pointer_pair_byte2_dispatch_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x03DD4E)?;

    cpu.charge(112);
    cpu.rts()
}
