use crate::prelude::*;

const LAST_ROW_INDEX: u8 = 6;
const ROW_BYTES: u8 = TIMED_ANIMATION_ROW_SIZE as u8;

pub fn player_timed_animation_step(cpu: &Cpu) -> Next {
    cpu.sync(0x01DAE0)?;

    let player = cpu.a[0].long();
    let row_index = object_slot::FRAME_INDEX.read(player);
    cpu.flags_cmp(row_index, LAST_ROW_INDEX);
    if row_index == LAST_ROW_INDEX {
        cpu.charge(112 + 56 + 112);
        return cpu.rts();
    }

    cpu.a[1].set_long(PLAYER_TIMED_ANIMATION_TABLE);
    cpu.d[0].set_long(u32::from(row_index));
    let row = PLAYER_TIMED_ANIMATION_TABLE + u32::from(row_index);
    let duration = timed_animation_row::DURATION.read(row);
    cpu.d[1].set_long(u32::from(duration));
    let timer = object_slot::FRAME_TIMER.read(player);
    cpu.flags_cmp(duration, timer);
    cpu.charge(112 + 70 + 84 + 28 + 84 + 28 + 98 + 84);
    if duration != timer {
        let counted = timer.wrapping_add(1);
        object_slot::FRAME_TIMER.write(player, counted);
        cpu.flags_add(timer, 1);
        cpu.charge(56 + 112 + 112);
        return cpu.rts();
    }
    cpu.charge(70);
    cpu.sync(0x01DB08)?;

    let player = cpu.a[0].long();
    let finished_index = object_slot::FRAME_INDEX.read(player);
    let next_index = finished_index.wrapping_add(ROW_BYTES);
    object_slot::FRAME_INDEX.write(player, next_index);
    cpu.flags_add(finished_index, ROW_BYTES);
    object_slot::FRAME_TIMER.write(player, 0);
    let animation = u16::from(
        timed_animation_row::ANIMATION_ID
            .read(cpu.a[1].long().wrapping_add(sign_extended(cpu.d[0].word()))),
    );
    cpu.d[0].set_long(u32::from(animation));
    player_object_layout::ANIMATION_ID.write(player, animation);
    cpu.flags_move(animation);
    cpu.charge(112 + 112 + 98 + 56 + 84 + 112);
    cpu.rts()
}
