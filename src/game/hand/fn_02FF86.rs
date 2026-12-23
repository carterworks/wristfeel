use crate::prelude::*;

const OFFSET_X: u16 = 0xA0;
const OFFSET_Y: u16 = 0x100;
const LAUNCH_VELOCITY_Y_NTSC: u16 = 0xF400;
const LAUNCH_VELOCITY_Y_PAL: u16 = 0xF19A;

pub fn object_launch_up_from_saved_camera(cpu: &Cpu) -> Next {
    cpu.sync(0x02FF86)?;

    let x = SAVED_CAMERA_X.read().wrapping_add(OFFSET_X);
    level_object::X.write(cpu.a[0].long(), x);

    let saved_y = SAVED_CAMERA_Y.read();
    let y = saved_y.wrapping_add(OFFSET_Y);
    cpu.x.set(y < saved_y);
    cpu.d[0].set_word(y);
    level_object::Y.write(cpu.a[0].long(), y);

    let mut velocity_y = LAUNCH_VELOCITY_Y_NTSC;
    cpu.charge(84 + 56 + 84 + 84 + 56 + 84 + 84 + 84);
    if IS_PAL.read() != 0 {
        velocity_y = LAUNCH_VELOCITY_Y_PAL;
        cpu.charge(56 + 84);
    } else {
        cpu.charge(70);
    }
    cpu.d[7].set_long(u32::from(velocity_y));
    object_slot::VELOCITY_X.write(cpu.a[0].long(), 0);
    object_slot::VELOCITY_Y.write(cpu.a[0].long(), velocity_y);
    cpu.flags_move(u32::from(velocity_y));

    cpu.charge(112 + 112);
    cpu.rts()
}
