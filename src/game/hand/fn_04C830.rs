use crate::prelude::*;

const CAMERA_X_PARALLAX_MASK: u16 = 0x0FFF;
const CAMERA_X_PARALLAX_SHIFT: u8 = 3;
const CAMERA_Y_PARALLAX_SHIFT_NTSC: u8 = 5;
const CAMERA_Y_PARALLAX_SHIFT_PAL: u8 = 6;

pub fn routine_210_place_with_parallax(cpu: &Cpu) -> Next {
    cpu.sync(0x04C830)?;
    let object = cpu.a[0].long();
    write_word(
        object_slot::POSITION_X.of(object),
        routine_210_object::BASE_X.read(object),
    );
    write_word(
        object_slot::POSITION_Y.of(object),
        routine_210_object::BASE_Y.read(object),
    );

    let view_x = read_word(CAMERA_X.address);
    let x_lag = (view_x & CAMERA_X_PARALLAX_MASK) >> CAMERA_X_PARALLAX_SHIFT;
    let parallax_x = view_x.wrapping_sub(x_lag);
    cpu.d[1].set_word(parallax_x);
    let view_y = read_word(CAMERA_Y.address);
    cpu.d[2].set_word(view_y);
    cpu.charge(140 + 140 + 70 + 84 + 28 + 56 + 84 + 28 + 84 + 28 + 84);
    let shift = if IS_PAL.read() != 0 {
        cpu.charge(56 + 126 + 70);
        CAMERA_Y_PARALLAX_SHIFT_PAL
    } else {
        cpu.charge(70 + 112);
        CAMERA_Y_PARALLAX_SHIFT_NTSC
    };
    let y_lag = view_y >> shift;
    cpu.d[0].set_word(y_lag);
    cpu.flags_move(y_lag);
    let is_last_bit_out = view_y >> (shift - 1) & 1 != 0;
    cpu.c.set(is_last_bit_out);
    // lsr sets X with the last bit shifted out
    cpu.x.set(is_last_bit_out);
    cpu.sync(0x04C862)?;

    let lag = cpu.d[0].word();
    let parallax_y = cpu.d[2].word().wrapping_sub(lag);
    cpu.d[2].set_word(parallax_y);
    let base_x = read_word(object_slot::POSITION_X.of(cpu.a[0].long()));
    write_word(
        object_slot::POSITION_X.of(cpu.a[0].long()),
        base_x.wrapping_add(cpu.d[1].word()),
    );
    let base_y = read_word(object_slot::POSITION_Y.of(cpu.a[0].long()));
    let y = base_y.wrapping_add(parallax_y);
    write_word(object_slot::POSITION_Y.of(cpu.a[0].long()), y);
    cpu.flags_add(base_y, parallax_y);
    cpu.charge(28 + 112 + 112 + 112);
    cpu.rts()
}
