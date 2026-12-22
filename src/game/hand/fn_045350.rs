use crate::prelude::*;

const X_PARALLAX_MASK: u16 = 0x07FF;
const X_PARALLAX_SHIFT: u8 = 2;
const NTSC_Y_PARALLAX_SHIFT: u8 = 5;
const PAL_Y_PARALLAX_SHIFT: u8 = 6;
const WRAPPING_SUBSTATE: u8 = 4;
const LEFT_MARGIN: u16 = 0x40;
const WRAP_DISTANCE: u16 = 0x400;
const HALF_WIDTH: u16 = 0x10;
const OFFSCREEN_LEFT_BIT: u8 = 0x02;

pub fn routine_224_parallax_follow_camera(cpu: &Cpu) -> Next {
    cpu.sync(0x045350)?;

    let object = cpu.a[0].long();
    let camera_left = read_word(CAMERA_X.address);
    let x_share = (camera_left & X_PARALLAX_MASK) >> X_PARALLAX_SHIFT;
    let x_delta = camera_left.wrapping_sub(x_share);
    cpu.d[1].set_word(x_delta);
    let camera_top = read_word(CAMERA_Y.address);
    cpu.d[2].set_word(camera_top);
    let shift = if IS_PAL.read() != 0 {
        PAL_Y_PARALLAX_SHIFT
    } else {
        NTSC_Y_PARALLAX_SHIFT
    };
    let y_share = camera_top >> shift;
    cpu.d[0].set_word(y_share);
    cpu.flags_move(y_share);
    let is_carried = camera_top >> (shift - 1) & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    if shift == PAL_Y_PARALLAX_SHIFT {
        cpu.charge(84 + 28 + 56 + 70 + 28 + 84 + 28 + 84 + 56 + 126 + 70);
    } else {
        cpu.charge(84 + 28 + 56 + 70 + 28 + 84 + 28 + 84 + 70 + 112);
    }

    cpu.sync(0x045372)?;
    let y_delta = camera_top.wrapping_sub(y_share);
    cpu.d[2].set_word(y_delta);
    cpu.x.set(y_share > camera_top);
    let substate = level_object::SUBSTATE.read(object);
    cpu.flags_cmp(substate, WRAPPING_SUBSTATE);
    let x = level_object::X.read(object);
    cpu.charge(28 + 112);
    if (substate as i8) < WRAPPING_SUBSTATE as i8 {
        let moved = x.wrapping_add(x_delta);
        level_object::X.write(object, moved);
        cpu.flags_add(x, x_delta);
        cpu.charge(56 + 112 + 70);
    } else {
        let mut placed = x_delta.wrapping_add(x);
        cpu.flags_add(x_delta, x);
        let camera_left_now = read_word(CAMERA_X.address);
        let left_limit = camera_left_now.wrapping_sub(LEFT_MARGIN);
        cpu.flags_sub(camera_left_now, LEFT_MARGIN);
        cpu.flags_cmp(left_limit, placed);
        cpu.d[0].set_word(left_limit);
        cpu.charge(70 + 84 + 84 + 56 + 28);
        if (left_limit as i16) < placed as i16 {
            cpu.charge(70);
        } else {
            let wrapped = placed.wrapping_add(WRAP_DISTANCE);
            cpu.flags_add(placed, WRAP_DISTANCE);
            placed = wrapped;
            cpu.charge(56 + 56);
        }
        cpu.d[1].set_word(placed);
        level_object::X.write(object, placed);
        cpu.flags_move(placed);
        cpu.charge(84);
    }

    cpu.sync(0x04539C)?;
    let y = level_object::Y.read(object);
    level_object::Y.write(object, y.wrapping_add(y_delta));
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags & !OFFSCREEN_LEFT_BIT);
    let right_edge = level_object::X.read(object).wrapping_add(HALF_WIDTH);
    let camera_left_now = read_word(CAMERA_X.address);
    let past = right_edge.wrapping_sub(camera_left_now);
    cpu.d[1].set_word(past);
    cpu.flags_sub(right_edge, camera_left_now);
    cpu.charge(112 + 140 + 84 + 56 + 84);
    if past as i16 >= 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) | OFFSCREEN_LEFT_BIT);
    cpu.z.set(true);
    cpu.charge(56 + 140 + 112);
    cpu.rts()
}
