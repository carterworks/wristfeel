use crate::prelude::*;

const LEAP_VELOCITY_Y: u16 = 0xFB80;
const LEAP_RIGHT: u16 = 0x0440;
const LEAP_LEFT: u16 = 0xFBC0;
const SCREEN_MIDDLE_X: u16 = 0x120;
const OTHER_LEFT_LIMIT: u16 = 0xF8;
const OTHER_RIGHT_LIMIT: u16 = 0x148;

pub fn object_leap_to_other_screen_side(cpu: &Cpu) -> Next {
    cpu.sync(0x02E232)?;

    let object = cpu.a[0].long();
    let other_x = object_slot::SCREEN_X.read(cpu.a[1].long());
    let mut velocity_y = LEAP_VELOCITY_Y;
    let own_x = object_slot::SCREEN_X.read(object);
    cpu.flags_cmp(own_x, SCREEN_MIDDLE_X);
    cpu.charge(84 + 56 + 112);

    let mut velocity_x;
    let other_offset;
    let leap;
    if own_x as i16 >= SCREEN_MIDDLE_X as i16 {
        velocity_x = LEAP_LEFT;
        other_offset = other_x.wrapping_sub(OTHER_RIGHT_LIMIT);
        cpu.flags_sub(other_x, OTHER_RIGHT_LIMIT);
        leap = other_offset & 0x8000 == 0;
        cpu.charge(70 + 56 + 56);
        if leap {
            cpu.charge(70);
        } else {
            cpu.charge(56);
        }
    } else {
        velocity_x = LEAP_RIGHT;
        other_offset = other_x.wrapping_sub(OTHER_LEFT_LIMIT);
        cpu.flags_sub(other_x, OTHER_LEFT_LIMIT);
        leap = other_offset & 0x8000 != 0;
        cpu.charge(56 + 56 + 56);
        if leap {
            cpu.charge(70);
        } else {
            cpu.charge(56 + 70);
        }
    }
    cpu.d[3].set_word(other_offset);

    if leap {
        cpu.d[0].set_word(velocity_x);
        cpu.d[1].set_word(velocity_y);
    } else {
        velocity_x = 0;
        velocity_y = 0;
        cpu.d[0].set_long(0);
        cpu.d[1].set_long(0);
        cpu.charge(28 + 28);
    }
    object_slot::VELOCITY_X.write(object, velocity_x);
    object_slot::VELOCITY_Y.write(object, velocity_y);
    cpu.flags_move(velocity_y);
    cpu.charge(84 + 84 + 112);
    cpu.rts()
}
