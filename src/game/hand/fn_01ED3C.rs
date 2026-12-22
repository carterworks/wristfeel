use crate::prelude::*;

const SPRITE_LOW_PRIORITY_BIT: u8 = 0x10;
const SCENE_WITH_AREAS: u8 = 4;
const START_OPTION_HIGH_PRIORITY: u8 = 0x01;
const START_OPTION_SET_LEVEL_FLAGS: u8 = 0x02;
const LEVEL_FLAG_START_BITS: u8 = 0x03;

pub fn player_apply_start_options(cpu: &Cpu) -> Next {
    cpu.sync(0x01ED3C)?;

    let player = cpu.a[0].long();
    object_slot::FLAGS.write(
        player,
        object_slot::FLAGS.read(player) | SPRITE_LOW_PRIORITY_BIT,
    );
    let scene = SCENE_ID.read();
    cpu.charge(84 + 140 + 28 + 84 + 56);
    let table_index;
    if scene == SCENE_WITH_AREAS {
        table_index = u32::from(PLAYER_AREA_INDEX.read());
        cpu.a[1].set_long(PLAYER_START_OPTIONS_BY_AREA_TABLE);
        cpu.charge(56 + 84 + 84);
    } else {
        table_index = u32::from(scene);
        cpu.a[1].set_long(PLAYER_START_OPTIONS_BY_SCENE_TABLE);
        cpu.charge(70);
    }
    let options = read_byte(cpu.a[1].long().wrapping_add(short_address(table_index)));
    cpu.d[0].set_long(table_index & 0xFF00 | u32::from(options));
    cpu.flags_move(options);
    cpu.charge(98 + 70);
    if options & START_OPTION_HIGH_PRIORITY != 0 {
        let old_flags = object_slot::FLAGS.read(player);
        object_slot::FLAGS.write(player, old_flags & !SPRITE_LOW_PRIORITY_BIT);
        cpu.z.set(old_flags & SPRITE_LOW_PRIORITY_BIT == 0);
        cpu.charge(56 + 140);
    } else {
        cpu.z.set(true);
        cpu.charge(70);
    }

    cpu.sync(0x01ED6E)?;

    if options & START_OPTION_SET_LEVEL_FLAGS == 0 {
        cpu.z.set(true);
        cpu.charge(70 + 70 + 112);
        return cpu.rts();
    }
    let level_flag = player_object_layout::LEVEL_FLAG.read(player);
    player_object_layout::LEVEL_FLAG.write(player, level_flag | LEVEL_FLAG_START_BITS);
    player_object_layout::SUBSTATE.write(player, 0);
    player_object_layout::AIM_ANGLE.write(player, 0);
    OBJECT_ANGLE_TARGET.write(0);
    cpu.flags_move(0u8);
    cpu.charge(70 + 56 + 140 + 140 + 112 + 112 + 140 + 112);
    cpu.rts()
}
