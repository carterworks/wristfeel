use crate::prelude::*;

const LOWEST_PLAYER_Y: u16 = 0xE0;
const NEAR_DISTANCE: u16 = 0x40;
const NEAR_STATE: u8 = 8;

pub fn object_wait_for_player_near(cpu: &Cpu) -> Next {
    cpu.sync(0x027F1C)?;

    let object = cpu.a[0].long();
    // lea of a short address: the register holds it sign-extended.
    cpu.a[1].set_long(short_address(PLAYER_OBJECT));
    let player_y = player_object_layout::Y.read(PLAYER_OBJECT);
    if player_y as i16 > LOWEST_PLAYER_Y as i16 {
        cpu.d[0].set_word(player_y);
        cpu.flags_cmp(player_y, LOWEST_PLAYER_Y);
        cpu.charge(70 + 56 + 84 + 56 + 70 + 112);
        return cpu.rts();
    }

    let player_x = player_object_layout::X.read(PLAYER_OBJECT);
    let object_x = read_word(object_slot::POSITION_X.of(object));
    let mut distance = player_x.wrapping_sub(object_x);
    cpu.charge(70 + 56 + 84 + 56 + 56 + 84 + 84);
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

    if distance as i16 > NEAR_DISTANCE as i16 {
        cpu.flags_cmp(distance, NEAR_DISTANCE);
        cpu.charge(70 + 112);
    } else {
        write_byte(object_slot::STATE.of(object), NEAR_STATE);
        cpu.flags_move(NEAR_STATE);
        cpu.charge(56 + 112 + 112);
    }
    cpu.rts()
}
