use crate::prelude::*;

const OBJECT_LIMIT_X_MIN_VALUE: u16 = 0x0EA8;

pub fn gameplay_b_set_object_limit_x_min_ea8(cpu: &Cpu) -> Next {
    cpu.sync(0x012C02)?;

    OBJECT_LIMIT_X_MIN.write(OBJECT_LIMIT_X_MIN_VALUE);
    cpu.flags_move(OBJECT_LIMIT_X_MIN_VALUE);

    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
