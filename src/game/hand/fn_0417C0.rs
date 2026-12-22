use crate::prelude::*;

pub fn terrain_slope_stop_x_and_shift_x(cpu: &Cpu) -> Next {
    cpu.sync(0x0417C0)?;

    let object = cpu.a[1].long();
    let shift = cpu.d[1].word();
    object_slot::VELOCITY_X.write(object, 0);
    let x = read_word(object_slot::POSITION_X.of(object));
    let shifted_x = x.wrapping_add(shift);
    write_word(object_slot::POSITION_X.of(object), shifted_x);
    cpu.flags_add(x, shift);

    cpu.charge(70 + 112 + 112 + 112);
    cpu.rts()
}
