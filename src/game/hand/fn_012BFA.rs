use crate::prelude::*;

const LIMIT_X_MIN_VALUE: u16 = 0x2A8;

pub fn gameplay_b_set_object_limit_x_min_2a8(cpu: &Cpu) -> Next {
    cpu.sync(0x012BFA)?;

    OBJECT_LIMIT_X_MIN.write(LIMIT_X_MIN_VALUE);
    cpu.flags_move(LIMIT_X_MIN_VALUE);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
