use crate::prelude::*;

pub fn level_object_set_a_y_high_byte_no_op(cpu: &Cpu) -> Next {
    cpu.sync(0x058456)?;

    cpu.charge(112);
    cpu.rts()
}
