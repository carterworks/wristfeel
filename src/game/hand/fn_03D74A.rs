use crate::prelude::*;

const NEAR_DISTANCE: u16 = 0xC0;
const PLAYER_STATE_MASK: u8 = 0x7F;
const WATCHED_PLAYER_STATE: u8 = 3;
const AIRBORNE: u8 = 0x02;
const NEAR_STATE: u8 = 8;

pub fn level_object_change_state_when_airborne_player_near(cpu: &Cpu) -> Next {
    cpu.sync(0x03D74A)?;

    let player = cpu.a[1].long();
    let own_x = level_object::X.read(cpu.a[0].long());
    let other_x = level_object::X.read(player);
    let distance = own_x.wrapping_sub(other_x);
    cpu.d[5].set_word(distance);
    cpu.charge(84 + 84 + 56);

    if distance as i16 >= NEAR_DISTANCE as i16 {
        cpu.flags_cmp(distance, NEAR_DISTANCE);
        cpu.charge(70);
    } else {
        cpu.charge(56 + 84 + 56 + 56);
        let player_state = player_object_layout::STATE.read(player) & PLAYER_STATE_MASK;
        cpu.d[0].set_byte(player_state);
        cpu.flags_cmp(player_state, WATCHED_PLAYER_STATE);
        if player_state != WATCHED_PLAYER_STATE {
            cpu.charge(70);
        } else {
            cpu.charge(56 + 112);
            let motion = player_object_layout::MOTION_FLAGS.read(player);
            cpu.z.set(motion & AIRBORNE == 0);
            if motion & AIRBORNE == 0 {
                cpu.charge(70);
            } else {
                level_object::STATE.write(cpu.a[0].long(), NEAR_STATE);
                // The new return address makes the rts publish the position instead of returning to
                // the caller.
                write_long(cpu.a[7].long(), OBJECT_PAIR_POSITION_PUBLISH);
                cpu.flags_move(OBJECT_PAIR_POSITION_PUBLISH);
                cpu.charge(56 + 112 + 140);
            }
        }
    }
    // X keeps the borrow of the subtraction: the compares, the btst and the stores leave X alone.
    cpu.x.set(own_x < other_x);
    cpu.charge(112);
    cpu.rts()
}
