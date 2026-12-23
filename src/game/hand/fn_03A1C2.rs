use crate::prelude::*;

const OFFSET_ROW_SHIFT: u8 = 2;
const QUARTER_PERIOD_BYTES: u32 = 0x80;
const SWING_SCALE_SHIFT: u8 = 6;

pub fn routine_4c8_place_part_on_owner(cpu: &Cpu) -> Next {
    cpu.sync(0x03A1C2)?;

    let part = cpu.a[0].long();
    let owner = cpu.a[1].long();
    let row_offset = u16::from(level_object::SUBSTATE.read(part)) << OFFSET_ROW_SHIFT;
    let mut offset_row = ROUTINE_4C8_PART_OFFSET_TABLE + u32::from(row_offset);
    let x = level_object::X
        .read(owner)
        .wrapping_add(read_word(offset_row));
    offset_row = offset_row.wrapping_add(2);
    let y = level_object::Y
        .read(owner)
        .wrapping_add(read_word(offset_row));
    cpu.d[1].set_word(x);
    cpu.d[2].set_word(y);
    let angle = u16::from(read_byte(routine_4c8_object::ANGLE.of(part)));
    let cosine_offset = u32::from(angle + angle);
    cpu.d[0].set_long(cosine_offset);
    cpu.flags_add(angle, angle);
    cpu.a[2].set_long(SINE_TABLE + QUARTER_PERIOD_BYTES);
    cpu.charge(28 + 84 + 70 + 84 + 84 + 98 + 98 + 28 + 84 + 28 + 84);

    cpu.sync(0x03A1E8)?;

    let cosine = read_word(cpu.a[2].long().wrapping_add(cosine_offset));
    let swing = ((cosine as i16).wrapping_neg() >> SWING_SCALE_SHIFT) as u16;
    cpu.d[3].set_word(swing);
    let x = x.wrapping_add(swing);
    cpu.d[1].set_word(x);
    let owner_offset = routine_4c8_owner::PART_Y_OFFSET.read(owner);
    let half_offset = (owner_offset as i16 >> 1) as u16;
    cpu.d[4].set_word(half_offset);
    let placed_y = y.wrapping_add(half_offset);
    cpu.d[2].set_word(placed_y);
    level_object::X.write(part, x);
    level_object::Y.write(part, placed_y);
    cpu.flags_add(y, half_offset);
    cpu.flags_move(placed_y);
    cpu.charge(98 + 28 + 126 + 28 + 84 + 56 + 28 + 84 + 84 + 112);
    cpu.rts()
}
