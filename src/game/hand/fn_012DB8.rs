use crate::prelude::*;

pub fn gameplay_b_call_table_slot_2_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x012DB8)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
