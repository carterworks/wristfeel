use crate::prelude::*;

pub fn level_object_step_dispatch(cpu: &Cpu) -> Next {
    cpu.sync(0x057526)?;

    let step_offset = object_slot::STEP_OFFSET.read(cpu.a[0].long());
    cpu.d[0].set_word(step_offset);
    cpu.flags_move(step_offset);

    let target = sign_extended(step_offset).wrapping_add(0x05752E) & 0xFFFFFF;
    cpu.charge(84 + 98);
    cpu.jump(target, 0x05752A)
}
