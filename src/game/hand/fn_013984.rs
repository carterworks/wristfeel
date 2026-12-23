use crate::prelude::*;

pub fn level_script_slot_4_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x013984)?;
    cpu.charge(112);
    cpu.rts()
}
