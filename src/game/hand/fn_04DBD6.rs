use crate::prelude::*;

pub fn gameplay_f_object_word_42_dispatch_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x04DBD6)?;

    cpu.charge(112);
    cpu.rts()
}
