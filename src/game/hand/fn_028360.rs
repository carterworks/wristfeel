use crate::prelude::*;

const MIRROR_BIT: u8 = 0x80;
const UNMIRRORED_MASK: u8 = 0x7F;
const REACH_X: u16 = 0x60;
const REACH_ABOVE: u16 = 0x80;
const NEXT_STATE_STEP: u8 = 4;

pub fn routine_478_wait_for_player_above(cpu: &Cpu) -> Next {
    cpu.sync(0x028360)?;
    let object = cpu.a[0].long();
    let player = short_address(PLAYER_OBJECT);
    cpu.a[1].set_long(player);
    let flags = level_object::FLAGS.read(object) & UNMIRRORED_MASK;
    level_object::FLAGS.write(object, flags);
    let self_x = level_object::X.read(object);
    let player_x = player_object_layout::X.read(player);
    let mut distance_x = self_x.wrapping_sub(player_x);
    cpu.flags_sub(self_x, player_x);
    cpu.charge(70 + 140 + 56 + 84 + 84);
    if (self_x as i16) < player_x as i16 {
        let mirrored = distance_x.wrapping_neg();
        cpu.flags_sub(0, distance_x);
        distance_x = mirrored;
        let unmirrored = level_object::FLAGS.read(object);
        cpu.z.set(unmirrored & MIRROR_BIT == 0);
        level_object::FLAGS.write(object, unmirrored | MIRROR_BIT);
        cpu.charge(56 + 28 + 140);
    } else {
        cpu.charge(70);
    }
    cpu.d[0].set_word(distance_x);
    cpu.sync(0x0288C4)?;

    let object = cpu.a[0].long();
    let player = cpu.a[1].long();
    let distance_x = cpu.d[0].word();
    cpu.flags_cmp(distance_x, REACH_X);
    if distance_x as i16 > REACH_X as i16 {
        cpu.charge(56 + 70 + 112);
        return cpu.rts();
    }
    let self_y = level_object::Y.read(object);
    let player_y = player_object_layout::Y.read(player);
    let height_above = self_y.wrapping_sub(player_y);
    cpu.d[0].set_word(height_above);
    cpu.flags_sub(self_y, player_y);
    cpu.charge(56 + 56 + 84 + 84);
    if (self_y as i16) < player_y as i16 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.flags_cmp(height_above, REACH_ABOVE);
    if height_above as i16 > REACH_ABOVE as i16 {
        cpu.charge(56 + 56 + 70 + 112);
        return cpu.rts();
    }
    object_slot::FRAME.write(object, 0);
    let state = level_object::STATE.read(object);
    let next_state = state.wrapping_add(NEXT_STATE_STEP);
    level_object::STATE.write(object, next_state);
    cpu.flags_add(state, NEXT_STATE_STEP);
    cpu.charge(56 + 56 + 56 + 112 + 112 + 112);
    cpu.rts()
}
