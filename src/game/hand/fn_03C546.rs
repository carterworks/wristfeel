use crate::prelude::*;

pub fn reverse_velocity_x_past_x_limits(cpu: &Cpu) -> Next {
    cpu.sync(0x03C546)?;

    let velocity = object_slot::VELOCITY_X.read(cpu.a[0].long()) as i16;
    let moving_left = velocity < 0;
    let limit: u16 = if moving_left { 0x2C0 } else { 0x400 };
    let x = level_object::X.read(cpu.a[0].long());
    cpu.d[0].set_word(limit);
    cpu.flags_cmp(limit, x);

    cpu.charge(84 + 56 + 84);
    if moving_left {
        cpu.charge(56);
    } else {
        cpu.charge(70);
    }
    let past_limit = (if moving_left {
        u8::from((x as i16) < limit as i16)
    } else {
        u8::from(x as i16 > limit as i16)
    }) != 0;
    if !past_limit {
        cpu.charge(56 + 112);
        return cpu.rts();
    }

    let reversed = (velocity as u16).wrapping_neg();
    object_slot::VELOCITY_X.write(cpu.a[0].long(), reversed);
    cpu.flags_sub(0, velocity as u16);
    cpu.charge(70 + 112 + 112);
    cpu.rts()
}
