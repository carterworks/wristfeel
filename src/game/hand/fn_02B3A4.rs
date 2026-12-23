use crate::prelude::*;

const LAUNCH_SPEED_X: u16 = 0x2246;
const LAUNCH_VELOCITY_Y: u16 = 0xE87D;

pub fn object_launch_away_from_player(cpu: &Cpu) -> Next {
    cpu.sync(0x02B3A4)?;

    let object = cpu.a[0].long();
    let player_x = player_object_layout::X.read(PLAYER_OBJECT);
    let own_x = read_word(object_slot::POSITION_X.of(object));
    let player_on_left = (player_x as i16) < own_x as i16;
    let mut velocity_x = LAUNCH_SPEED_X;
    cpu.charge(56 + 84 + 84 + 84 + 112 + 112);

    if player_on_left {
        cpu.charge(70);
    } else {
        velocity_x = LAUNCH_SPEED_X.wrapping_neg();
        // X survives from the neg.w, which sets it for any nonzero operand.
        cpu.x.set(true);
        cpu.charge(56 + 28);
    }

    object_slot::VELOCITY_X.write(object, velocity_x);
    object_slot::VELOCITY_Y.write(object, LAUNCH_VELOCITY_Y);
    cpu.d[0].set_word(velocity_x);
    cpu.d[1].set_word(player_x);
    cpu.flags_move(LAUNCH_VELOCITY_Y);

    cpu.rts()
}
