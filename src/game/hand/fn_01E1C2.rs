use crate::prelude::*;

const AIRBORNE_BIT: u8 = 0x02;
const FACING_BIT: u8 = 0x01;
const AIRBORNE_ROWS: u8 = 4;

pub fn player_carry_held_object(cpu: &Cpu) -> Next {
    cpu.sync(0x01E1C2)?;
    let player = cpu.a[0].long();
    cpu.charge(28 + 112);
    let motion = player_object_layout::MOTION_FLAGS.read(player);
    let mut first_row: u8 = 0;
    if motion & AIRBORNE_BIT != 0 {
        first_row = AIRBORNE_ROWS;
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    let frame = object_slot::FRAME_INDEX.read(player);
    let row_slot = first_row.wrapping_add(frame);
    cpu.flags_add(first_row, frame);
    let row_offset = u32::from(read_byte(
        HELD_OBJECT_OFFSET_ROW_TABLE + u32::from(row_slot),
    ));
    cpu.d[0].set_long(row_offset);
    let row = HELD_OBJECT_OFFSET_TABLE + row_offset;
    let mut dx = frame_offset_row::DX.read(row);
    let dy = frame_offset_row::DY.read(row);
    cpu.flags_move(dy);
    cpu.charge(84 + 98 + 98 + 98 + 112);
    let facing = player_object_layout::MOTION_FLAGS.read(player);
    cpu.z.set(facing & FACING_BIT == 0);
    if facing & FACING_BIT != 0 {
        let mirrored = dx.wrapping_neg();
        cpu.flags_sub(0, dx);
        dx = mirrored;
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_word(dx);
    cpu.d[2].set_word(dy);
    cpu.sync(0x01E1E8)?;

    let player = cpu.a[0].long();
    let offset_x = cpu.d[1].word();
    let offset_y = cpu.d[2].word();
    let player_x = player_object_layout::X.read(player);
    let player_y = player_object_layout::Y.read(player);
    let held_x = offset_x.wrapping_add(player_x);
    let held_y = offset_y.wrapping_add(player_y);
    cpu.d[1].set_word(held_x);
    cpu.d[2].set_word(held_y);
    cpu.flags_add(offset_y, player_y);
    let held = sign_extended(player_object_layout::HELD_OBJECT.read(player));
    cpu.a[1].set_long(held);
    write_word(object_slot::POSITION_X.of(held), held_x);
    write_word(object_slot::POSITION_Y.of(held), held_y);
    cpu.flags_move(cpu.d[0].byte());
    cpu.charge(84 + 84 + 84 + 84 + 84 + 28 + 112);
    cpu.rts()
}
