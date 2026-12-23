use crate::prelude::*;

const PATROL_RIGHT: u16 = 0x0080;
const PATROL_LEFT: u16 = 0xFF80;
const BOB_DOWN: u16 = 0x0100;
const BOB_UP: u16 = 0xFF00;
const BOB_FRAME_BIT: u8 = 0x10;

pub fn state_timer_object_patrol_step(cpu: &Cpu) -> Next {
    cpu.sync(0x023862)?;

    let object = cpu.a[0].long();
    let x = level_object::X.read(object);
    cpu.d[1].set_word(x);
    let velocity_x = object_slot::VELOCITY_X.read(object);
    cpu.d[0].set_word(velocity_x);
    cpu.flags_move(velocity_x);
    cpu.charge(84 + 84);
    let turn_right;
    if (velocity_x as i16) < 0 {
        let left_x = state_timer_object::LEFT_X.read(object);
        cpu.flags_cmp(x, left_x);
        turn_right = (x as i16) <= left_x as i16;
        cpu.charge(70 + 84);
        if turn_right {
            cpu.charge(70 + 112 + 70);
        } else {
            cpu.charge(56 + 112);
        }
    } else {
        let right_x = state_timer_object::RIGHT_X.read(object);
        cpu.flags_cmp(x, right_x);
        turn_right = (x as i16) < right_x as i16;
        cpu.charge(56 + 84);
        if turn_right {
            cpu.charge(56 + 112 + 70);
        } else {
            cpu.charge(70 + 112);
        }
    }
    object_slot::VELOCITY_X.write(
        object,
        if turn_right {
            PATROL_RIGHT
        } else {
            PATROL_LEFT
        },
    );

    let frames_low = state_timer_object_bytes::STATE_FRAMES_LOW.read(object);
    let bob_down = frames_low & BOB_FRAME_BIT != 0;
    let velocity_y = if bob_down { BOB_DOWN } else { BOB_UP };
    object_slot::VELOCITY_Y.write(object, velocity_y);
    cpu.flags_move(velocity_y);
    cpu.charge(112);
    if bob_down {
        cpu.charge(56 + 112 + 70);
    } else {
        cpu.charge(70 + 112);
    }
    cpu.charge(112);
    cpu.rts()
}
