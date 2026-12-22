use crate::prelude::*;

const HALF_SECTOR: u8 = 8;

pub fn player_set_animation_by_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x01618E)?;

    let player = cpu.a[0].long();
    let rounded_angle = player_object_layout::MOVE_ANGLE
        .read(player)
        .wrapping_add(HALF_SECTOR);
    let sector = u16::from(rounded_angle >> 4);
    let offset_index = u32::from(sector * 2);
    let animation = read_word(PLAYER_ANGLE_ANIMATION_TABLE + offset_index);
    cpu.d[0].set_long(offset_index);
    player_object_layout::ANIMATION_ID.write(player, animation);
    // X stays from the add.w that doubled the sector; the move.w sets the rest.
    cpu.flags_add(sector, sector);
    cpu.flags_move(animation);

    cpu.charge(28 + 84 + 28 + 42 + 56 + 28 + 154 + 84);
    cpu.jump(PALETTE_FADE_UPDATE, 0x0161A0)
}
