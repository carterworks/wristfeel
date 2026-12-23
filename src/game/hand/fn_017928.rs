use crate::prelude::*;

pub fn level_object_clear_state(cpu: &Cpu) -> Next {
    cpu.sync(0x017928)?;

    level_object::STATE.write(cpu.a[0].long(), 0);
    cpu.flags_move(0u8);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
