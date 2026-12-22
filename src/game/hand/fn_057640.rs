use crate::prelude::*;

pub fn level_object_slot_4_dispatch_state(cpu: &Cpu) -> Next {
    cpu.sync(0x057640)?;

    let state = level_object::STATE.read(cpu.a[0].long());
    cpu.d[0].set_long(u32::from(state));
    cpu.flags_move(state);

    let target = 0x05764A + u32::from(state);
    cpu.charge(28 + 84 + 98);
    cpu.jump(target, 0x057646)
}
