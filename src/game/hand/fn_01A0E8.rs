use crate::prelude::*;

pub fn object_y_compare_shared_value(cpu: &Cpu) -> Next {
    cpu.sync(0x01A0E8)?;

    let y = read_word(object_slot::POSITION_Y.of(cpu.a[0].long()));
    let shared = read_word(GAMEPLAY_SHARED_VALUE.address);
    cpu.d[0].set_word(y);
    cpu.flags_cmp(y, shared);

    // The bls lands on the rts either way; only its not-taken time differs.
    cpu.charge(84 + 84 + 70 + 112);
    if y > shared {
        cpu.charge(14);
    }
    cpu.rts()
}
