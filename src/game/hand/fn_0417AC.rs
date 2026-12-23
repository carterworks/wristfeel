use crate::prelude::*;

pub fn object_fields_load_overwritten(cpu: &Cpu) -> Next {
    cpu.sync(0x0417AC)?;

    // Each load overwrites the last, so only the high byte of the +0x48 word and the state byte
    // survive in d1.
    let previous = object_slot::PREVIOUS.read(cpu.a[1].long());
    let state = level_object::STATE.read(cpu.a[1].long());

    cpu.d[1].set_long(u32::from(previous & 0xFF00 | u16::from(state)));
    cpu.flags_move(state);
    cpu.charge(70 + 4 * 28 + 6 * 84 + 112);
    cpu.rts()
}
