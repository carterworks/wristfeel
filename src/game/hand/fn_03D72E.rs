use crate::prelude::*;

const RIGHT_LIMIT: u16 = 0x0270;

pub fn level_object_clamp_x_at_270(cpu: &Cpu) -> Next {
    cpu.sync(0x03D72E)?;

    let object = cpu.a[0].long();
    let x = level_object::X.read(object);
    cpu.d[0].set_word(RIGHT_LIMIT);

    if (x as i16) < RIGHT_LIMIT as i16 {
        cpu.flags_cmp(RIGHT_LIMIT, x);
        cpu.charge(56 + 84 + 70 + 112);
        return cpu.rts();
    }

    object_slot::VELOCITY_X.write(object, 0);
    write_word(ANCHOR_X_FIXED.address, RIGHT_LIMIT);
    level_object::X.write(object, RIGHT_LIMIT);
    cpu.flags_move(RIGHT_LIMIT);

    cpu.charge(56 + 84 + 84 + 112 + 84 + 84 + 112);
    cpu.rts()
}
