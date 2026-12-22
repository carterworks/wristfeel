use crate::prelude::*;

const TOP_LIMIT: i16 = -0x30;
const CLAMPED_STATE: u8 = 4;

pub fn level_object_clamp_y_at_minus_30(cpu: &Cpu) -> Next {
    cpu.sync(0x03C50A)?;

    let object = cpu.a[0].long();
    let limit = TOP_LIMIT as u16;
    let y = level_object::Y.read(object);
    cpu.d[0].set_word(limit);

    if y as i16 > TOP_LIMIT {
        cpu.flags_cmp(limit, y);
        cpu.charge(56 + 84 + 70 + 112);
        return cpu.rts();
    }

    level_object::Y.write(object, limit);
    level_object::STATE.write(object, CLAMPED_STATE);
    // The new return address makes the rts draw the object and skip the rest of the caller.
    write_long(cpu.a[7].long(), OBJECT_DRAW_LIST_ADD_JUMP_03C56A);
    cpu.flags_move(OBJECT_DRAW_LIST_ADD_JUMP_03C56A);

    cpu.charge(56 + 84 + 56 + 84 + 112 + 140 + 112);
    cpu.rts()
}
