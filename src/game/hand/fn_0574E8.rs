use crate::prelude::*;

const FLOOR_Y: u16 = 0xF0;
const REST_FRAMES: u16 = 0x0A;

pub fn level_object_rebound_from_floor(cpu: &Cpu) -> Next {
    cpu.sync(0x0574E8)?;

    let object = cpu.a[0].long();
    let y = read_word(object_slot::POSITION_Y.of(object));
    cpu.d[1].set_word(y);
    if (y as i16) < FLOOR_Y as i16 {
        cpu.flags_cmp(y, FLOOR_Y);
        cpu.charge(84 + 56 + 56 + 70);
        return cpu.jump(OBJECT_ACCELERATE_AND_MOVE, 0x0574F2);
    }
    if y != FLOOR_Y {
        floor_rebound_object::REST_FRAMES.write(object, REST_FRAMES);
        write_word(object_slot::POSITION_Y.of(object), FLOOR_Y);
        cpu.flags_move(FLOOR_Y);
        cpu.charge(84 + 56 + 70 + 56 + 112 + 112 + 112);
        return cpu.rts();
    }

    cpu.d[1].set_long(1);
    let rest = floor_rebound_object::REST_FRAMES.read(object);
    let rest_left = rest.wrapping_sub(1);
    floor_rebound_object::REST_FRAMES.write(object, rest_left);
    if rest_left as i16 >= 0 {
        cpu.flags_sub(rest, 1);
        cpu.charge(84 + 56 + 70 + 70 + 28 + 112 + 56 + 112);
        return cpu.rts();
    }
    let velocity = object_slot::VELOCITY_Y.read(object);
    let rebound = velocity.wrapping_neg();
    cpu.d[1].set_long(u32::from(rebound));
    object_slot::VELOCITY_Y.write(object, rebound);
    // X stays from the neg.w; the move.w sets the rest.
    cpu.flags_sub(0, velocity);
    cpu.flags_move(rebound);
    cpu.charge(84 + 56 + 70 + 70 + 28 + 112 + 70 + 84 + 28 + 84 + 70);
    cpu.jump(OBJECT_ACCELERATE_AND_MOVE, 0x05751A)
}
