use crate::prelude::*;

const NEAR_DISTANCE: i16 = 0x40;
const NEAR_MIN_FRAMES: u16 = 0x10;
const MIN_FRAMES: u16 = 0xC0;
const NEXT_STATE: u8 = 0x0C;

pub fn state_timer_object_end_patrol_after_frames(cpu: &Cpu) -> Next {
    cpu.sync(0x023834)?;

    let object = cpu.a[0].long();
    // lea of a short address: the register holds it sign-extended.
    cpu.a[1].set_long(short_address(PLAYER_OBJECT));
    let player_x = read_word(object_slot::POSITION_X.of(cpu.a[1].long()));
    let object_x = read_word(object_slot::POSITION_X.of(object));
    let mut distance = player_x.wrapping_sub(object_x);
    cpu.charge(56 + 84 + 84);
    // X comes from the sub, or from the neg when the difference is negated; cmp and move leave it.
    cpu.flags_sub(player_x, object_x);
    if (player_x as i16) < object_x as i16 {
        distance = distance.wrapping_neg();
        cpu.x.set(distance != 0);
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[0].set_word(distance);
    cpu.charge(56);

    let frames = state_timer_object::STATE_FRAMES.read(object);
    if distance as i16 > NEAR_DISTANCE {
        cpu.charge(70);
    } else {
        cpu.charge(56 + 112);
        if (frames as i16) < NEAR_MIN_FRAMES as i16 {
            cpu.flags_cmp(frames, NEAR_MIN_FRAMES);
            cpu.charge(70 + 112);
            return cpu.rts();
        }
        cpu.charge(56);
    }

    cpu.charge(112);
    if (frames as i16) < MIN_FRAMES as i16 {
        cpu.flags_cmp(frames, MIN_FRAMES);
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    write_byte(object_slot::STATE.of(object), NEXT_STATE);
    cpu.flags_move(NEXT_STATE);
    cpu.charge(56 + 112 + 112);
    cpu.rts()
}
