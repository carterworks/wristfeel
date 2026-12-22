use crate::prelude::*;

pub fn gameplay_e_global_phase_12_no_op_1(cpu: &Cpu) -> Next {
    cpu.sync(0x036518)?;

    cpu.charge(70 + 112);
    cpu.rts()
}
