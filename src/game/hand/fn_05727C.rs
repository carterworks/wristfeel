use crate::prelude::*;

pub fn level_object_slot_2_dispatch_state(cpu: &Cpu) -> Next {
    cpu.sync(0x05727C)?;

    let state = level_object::STATE.read(cpu.a[0].long());
    cpu.d[0].set_long(u32::from(state));
    cpu.flags_move(state);

    let target = 0x057286 + u32::from(state);
    cpu.charge(28 + 84 + 98);
    cpu.jump(target, 0x057282)
}
