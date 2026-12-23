use crate::prelude::*;

const FIRST_ANIMATION_ID: u16 = 0x15;
const LOOKUP_ENABLE_BIT: u8 = 0x01;

pub fn player_anim_lookup_byte_from_ids_15(cpu: &Cpu) -> Next {
    cpu.sync(0x018310)?;

    let player = cpu.a[0].long();
    player_object_layout::ANIM_LOOKUP_BYTE.write(player, 0);
    let level_flag = player_object_layout::LEVEL_FLAG.read(player);
    if level_flag & LOOKUP_ENABLE_BIT == 0 {
        cpu.flags_move(0u8);
        cpu.charge(112 + 112 + 70 + 112);
        return cpu.rts();
    }

    let animation_id = player_object_layout::ANIMATION_ID.read(player);
    let entry = animation_id.wrapping_sub(FIRST_ANIMATION_ID);
    cpu.flags_sub(animation_id, FIRST_ANIMATION_ID);
    let lookup = read_byte(PLAYER_ANIM_FROM_15_BYTE_TABLE.wrapping_add(sign_extended(entry)));
    cpu.d[0].set_word(entry & 0xFF00 | u16::from(lookup));
    player_object_layout::ANIM_LOOKUP_BYTE.write(player, lookup);
    cpu.flags_move(lookup);

    cpu.charge(112 + 112 + 56 + 84 + 56 + 98 + 84 + 112);
    cpu.rts()
}
