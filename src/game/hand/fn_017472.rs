use crate::prelude::*;

const FALL_FRAMES_LIMIT: u8 = 0x7F;

pub fn fall_with_speed_cap(cpu: &Cpu) -> Next {
    cpu.sync(0x017472)?;

    let max_speed = LEVEL_BOUND_Y_MAX.read();
    cpu.d[1].set_word(max_speed);
    let speed = object_slot::VELOCITY_Y.read(cpu.a[0].long());

    cpu.charge(84 + 84);
    if (speed as i16) < 0 {
        cpu.charge(70);
    } else {
        cpu.charge(56 + 112);
        let fall_frames = falling_object_layout::FALL_FRAMES.read(cpu.a[0].long());
        if fall_frames == FALL_FRAMES_LIMIT {
            cpu.charge(70);
        } else {
            falling_object_layout::FALL_FRAMES.write(cpu.a[0].long(), fall_frames.wrapping_add(1));
            cpu.charge(56 + 112);
        }
    }

    let gravity = LEVEL_BOUND_Y_SPAN.read();
    let mut new_speed = speed.wrapping_add(gravity);
    cpu.flags_add(speed, gravity);
    cpu.charge(84 + 28);
    if (new_speed as i16) <= max_speed as i16 {
        cpu.charge(70);
    } else {
        new_speed = max_speed;
        cpu.charge(56 + 28);
    }

    cpu.d[0].set_word(new_speed);
    object_slot::VELOCITY_Y.write(cpu.a[0].long(), new_speed);
    cpu.flags_move(new_speed);
    cpu.charge(84 + 112);
    cpu.rts()
}
