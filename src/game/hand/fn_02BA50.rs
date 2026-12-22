use crate::prelude::*;

const RIGHT_MARGIN: u16 = 0x190;
const LEFT_MARGIN: u16 = 0x50;

pub fn object_x_outside_camera_window(cpu: &Cpu) -> Next {
    cpu.sync(0x02BA50)?;

    let x = read_word(object_slot::POSITION_X.of(cpu.a[0].long()));
    cpu.d[1].set_word(x);

    let mut camera = read_word(CAMERA_X.address);
    let right_edge = camera.wrapping_add(RIGHT_MARGIN);
    // X survives from the addi that formed the edge: cmp and moveq leave X alone.
    cpu.x
        .set(u32::from(camera) + u32::from(RIGHT_MARGIN) > 0xFFFF);
    cpu.charge(84 + 84 + 56 + 28);
    let outside;
    if x as i16 >= right_edge as i16 {
        cpu.charge(70);
        outside = true;
    } else {
        camera = read_word(CAMERA_X.address);
        let left_edge = camera.wrapping_sub(LEFT_MARGIN);
        cpu.x.set(camera >= LEFT_MARGIN);
        outside = (x as i16) <= left_edge as i16;
        cpu.charge(56 + 84 + 56 + 28);
        if outside {
            cpu.charge(70);
        } else {
            cpu.charge(56);
        }
    }

    cpu.d[0].set_long(u32::from(outside));
    cpu.flags_move(u32::from(outside));
    cpu.charge(28 + 112);
    cpu.rts()
}
