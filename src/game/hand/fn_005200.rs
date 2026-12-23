use crate::prelude::*;

const ANIMATION_ENDED_BIT: u8 = 0x04;

pub fn player_animation_id_update(cpu: &Cpu) -> Next {
    cpu.sync(0x005200)?;

    let player = cpu.a[0].long();
    let animation = object_slot::ANIMATION.read(player);
    cpu.d[0].set_word(animation);
    let record = cpu.a[1].long().wrapping_add(sign_extended(read_word(
        cpu.a[1].long().wrapping_add(sign_extended(animation)),
    )));
    cpu.a[1].set_long(record);

    if animation_id_record::FRAME_COUNT.read(record) == 0 {
        object_slot::FRAME_INDEX.write(player, 0);
        let first_id = animation_id_record::ANIMATION_IDS.read(record);
        player_object_layout::ANIMATION_ID.write(player, first_id);
        cpu.flags_move(first_id);
        cpu.charge(84 + 126 + 56 + 70 + 112 + 140 + 112);
        return cpu.rts();
    }

    let timer_before = object_slot::FRAME_TIMER.read(player);
    let timer = timer_before.wrapping_add(1);
    cpu.flags_add(timer_before, 1);
    let duration = animation_id_record::FRAME_DURATION.read(record);
    cpu.flags_cmp(timer, duration);
    cpu.charge(84 + 126 + 56 + 56 + 84 + 28 + 84);
    if timer < duration {
        cpu.d[0].set_byte(timer);
        cpu.charge(70);
    } else {
        let index = object_slot::FRAME_INDEX.read(player);
        object_slot::FRAME_INDEX.write(player, index.wrapping_add(1));
        cpu.x.set(index == 0xFF);
        cpu.d[0].set_long(0);
        cpu.flags_move(0u32);
        cpu.charge(56 + 112 + 28);
    }

    cpu.sync(0x00521E)?;
    object_slot::FRAME_TIMER.write(player, cpu.d[0].byte());
    let mut index = object_slot::FRAME_INDEX.read(player);
    cpu.charge(84 + 28 + 84 + 56 + 28 + 154 + 112);
    if index < animation_id_record::FRAME_COUNT.read(record) {
        cpu.charge(70);
    } else {
        object_slot::FRAME_INDEX.write(player, 0);
        object_slot::FLAGS.write(
            player,
            object_slot::FLAGS.read(player) | ANIMATION_ENDED_BIT,
        );
        index = 0;
        cpu.charge(56 + 112 + 28 + 140);
    }
    let id_offset = u32::from(u16::from(index) * 2);
    cpu.d[0].set_long(id_offset);
    cpu.x.set(false);
    let id = animation_id_record::ANIMATION_IDS.read(record.wrapping_add(id_offset));
    player_object_layout::ANIMATION_ID.write(player, id);
    cpu.flags_move(id);
    cpu.rts()
}
