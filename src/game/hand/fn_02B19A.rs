use crate::prelude::*;

const PARALLAX_SHIFT: u8 = 3;
const PARALLAX_BASE: u16 = 0x128;
const DIRECTION_OFFSET: u16 = 0x20;

pub fn parallax_x_from_camera(cpu: &Cpu) -> Next {
    cpu.sync(0x02B19A)?;

    let camera = read_word(CAMERA_X.address);
    let slowed = (camera >> PARALLAX_SHIFT)
        .wrapping_neg()
        .wrapping_add(PARALLAX_BASE)
        .wrapping_add(camera);
    let moving_left = (object_slot::VELOCITY_X.read(cpu.a[0].long()) as i16) < 0;
    let offset = if moving_left {
        DIRECTION_OFFSET
    } else {
        DIRECTION_OFFSET.wrapping_neg()
    };
    let parallax = slowed.wrapping_add(offset);

    cpu.d[0].set_word(parallax);
    cpu.d[1].set_word(offset);
    cpu.flags_add(slowed, offset);

    if moving_left {
        cpu.charge(84 + 28 + 42 + 42 + 28 + 56 + 28 + 56 + 84 + 70 + 28 + 112);
    } else {
        cpu.charge(84 + 28 + 42 + 42 + 28 + 56 + 28 + 56 + 84 + 56 + 28 + 28 + 112);
    }
    cpu.rts()
}
