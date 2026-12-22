use crate::prelude::*;

const VELOCITY_TO_FIXED_SHIFT: u8 = 8;

fn velocity_to_fixed(cpu: &Cpu, velocity: u16) -> u32 {
    let step = sign_extended(velocity) << VELOCITY_TO_FIXED_SHIFT;
    cpu.flags_move(step);
    // asl of a sign-extended word by 8 never changes the sign, so V stays 0 and C/X get the sign
    // bit.
    let is_carried = (velocity as i16) < 0;
    cpu.c.set(is_carried);
    cpu.x.set(is_carried);
    step
}

fn add_fixed(cpu: &Cpu, field: u32, step: u32) -> u32 {
    let old = read_long(cpu.a[0].long().wrapping_add(field));
    let sum = old.wrapping_add(step);
    write_long(cpu.a[0].long().wrapping_add(field), sum);
    cpu.flags_add(old, step);
    sum
}

pub fn screen_space_object_move(cpu: &Cpu) -> Next {
    cpu.sync(0x01DDD4)?;

    cpu.d[1].set_long(velocity_to_fixed(
        cpu,
        object_slot::VELOCITY_X.read(cpu.a[0].long()),
    ));
    add_fixed(
        cpu,
        screen_space_object_layout::SCREEN_X_FIXED.offset,
        cpu.d[1].long(),
    );
    cpu.d[2].set_long(velocity_to_fixed(
        cpu,
        object_slot::VELOCITY_Y.read(cpu.a[0].long()),
    ));
    cpu.charge(84 + 28 + 56 + 112 + 168 + 84 + 28 + 56 + 112);
    cpu.sync(0x01DDE8)?;

    add_fixed(
        cpu,
        screen_space_object_layout::SCREEN_Y_FIXED.offset,
        cpu.d[2].long(),
    );
    let screen_x = read_word(screen_space_object_layout::SCREEN_X_FIXED.of(cpu.a[0].long()));
    let screen_y = read_word(screen_space_object_layout::SCREEN_Y_FIXED.of(cpu.a[0].long()));
    cpu.d[1].set_word(screen_x);
    cpu.d[2].set_word(screen_y);
    cpu.flags_move(screen_y);
    object_slot::SCREEN_X.write(cpu.a[0].long(), screen_x);
    object_slot::SCREEN_Y.write(cpu.a[0].long(), screen_y);
    cpu.charge(168 + 84 + 84 + 84 + 56 + 112);
    cpu.rts()
}
