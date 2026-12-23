use crate::prelude::*;

const NEAR_DISTANCE: u16 = 0x40;
const HEIGHT_MARGIN: u16 = 8;
const NEAR_STATE: u8 = 0x34;

pub fn object_change_state_when_player_near_below(cpu: &Cpu) -> Next {
    cpu.sync(0x0279C8)?;

    let object = cpu.a[0].long();
    // lea of a short address: the register holds it sign-extended.
    cpu.a[1].set_long(short_address(PLAYER_OBJECT));
    let player_x = player_object_layout::X.read(PLAYER_OBJECT);
    let object_x = read_word(object_slot::POSITION_X.of(object));
    let mut distance = player_x.wrapping_sub(object_x);
    cpu.flags_sub(player_x, object_x);
    cpu.charge(56 + 84 + 84);
    if player_x as i16 > object_x as i16 {
        cpu.charge(70);
    } else {
        distance = distance.wrapping_neg();
        cpu.x.set(distance != 0);
        cpu.charge(56 + 28);
    }
    cpu.charge(56);

    if distance as i16 > NEAR_DISTANCE as i16 {
        cpu.d[0].set_word(distance);
        cpu.flags_cmp(distance, NEAR_DISTANCE);
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let object_y = read_word(object_slot::POSITION_Y.of(object));
    let raised_y = object_y.wrapping_sub(HEIGHT_MARGIN);
    let player_y = player_object_layout::Y.read(PLAYER_OBJECT);
    cpu.d[0].set_word(raised_y);
    // X comes from the subq that raised the y: cmp and move leave X alone.
    cpu.x.set(object_y < HEIGHT_MARGIN);
    cpu.charge(56 + 84 + 28 + 84);
    if raised_y as i16 > player_y as i16 {
        cpu.flags_cmp(raised_y, player_y);
        cpu.charge(70 + 112);
    } else {
        write_byte(object_slot::STATE.of(object), NEAR_STATE);
        cpu.flags_move(NEAR_STATE);
        cpu.charge(56 + 112 + 112);
    }
    cpu.rts()
}
