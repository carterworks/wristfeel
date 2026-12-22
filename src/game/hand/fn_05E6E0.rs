use crate::prelude::*;

pub fn level_bytecode_call_no_op_2(cpu: &Cpu) -> Next {
    cpu.sync(0x05E6E0)?;

    cpu.charge(112);
    cpu.rts()
}
