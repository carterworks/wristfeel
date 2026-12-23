use crate::prelude::*;

pub fn camera_outside_object_window(cpu: &Cpu) -> Next {
    cpu.sync(0x0423F0)?;

    let object = cpu.a[0].long();
    let mut outside: u32 = 1;
    let view_x = read_word(CAMERA_X.address) as i16;
    cpu.d[0].set_word(view_x as u16);
    if view_x > camera_window_object::CAMERA_X_MAX.read(object) as i16 {
        cpu.charge(84 + 84 + 70 + 28 + 112);
    } else if view_x < camera_window_object::CAMERA_X_MIN.read(object) as i16 {
        cpu.charge(84 + 84 + 56 + 84 + 70 + 28 + 112);
    } else {
        let view_y = read_word(CAMERA_Y.address) as i16;
        cpu.d[0].set_word(view_y as u16);
        if view_y > camera_window_object::CAMERA_Y_MAX.read(object) as i16 {
            cpu.charge(84 + 84 + 56 + 84 + 56 + 84 + 84 + 70 + 28 + 112);
        } else if view_y < camera_window_object::CAMERA_Y_MIN.read(object) as i16 {
            cpu.charge(84 + 84 + 56 + 84 + 56 + 84 + 84 + 56 + 84 + 70 + 28 + 112);
        } else {
            outside = 0;
            cpu.charge(84 + 84 + 56 + 84 + 56 + 84 + 84 + 56 + 84 + 56 + 28 + 112);
        }
    }

    cpu.d[0].set_long(outside);
    cpu.flags_move(outside);
    cpu.rts()
}
