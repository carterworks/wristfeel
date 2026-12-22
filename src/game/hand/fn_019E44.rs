use crate::prelude::*;

pub fn level_object_compare_y_with_shared_value(cpu: &Cpu) -> Next {
    cpu.sync(0x019E44)?;

    let y = level_object::Y.read(cpu.a[0].long());
    let limit = read_word(GAMEPLAY_SHARED_VALUE.address);
    cpu.d[0].set_word(y);
    cpu.flags_cmp(y, limit);

    // The bls lands on the rts either way; only its timing depends on the comparison.
    if y <= limit {
        cpu.charge(84 + 84 + 70 + 112);
    } else {
        cpu.charge(84 + 84 + 84 + 112);
    }
    cpu.rts()
}
