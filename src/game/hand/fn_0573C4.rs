use crate::prelude::*;

pub fn level_bytecode_call_no_op_1(cpu: &Cpu) -> Next {
    cpu.sync(0x0573C4)?;

    cpu.charge(112);
    cpu.rts()
}
