use crate::prelude::*;

const DIAGONAL_SCALE: i32 = 0xB5;
const DIAGONAL_SHIFT: u8 = 8;
const START_ANGLE: u16 = 0x4000;

pub fn orbit_object_offset_down_right(cpu: &Cpu) -> Next {
    cpu.sync(0x041530)?;

    let radius = i32::from(cpu.d[3].word() as i16);
    let scaled = ((radius * DIAGONAL_SCALE) >> DIAGONAL_SHIFT) as u32;
    let offset = scaled as u16;
    let centre_x = cpu.d[5].word();
    let centre_y = cpu.d[6].word();
    let moved_x = centre_x.wrapping_add(offset);
    let moved_y = centre_y.wrapping_add(offset);

    cpu.d[3].set_long(scaled);
    cpu.d[5].set_word(moved_x);
    cpu.d[6].set_word(moved_y);
    orbit_object_layout::ANGLE.write(cpu.a[0].long(), START_ANGLE);

    // X keeps the carry of the centre y update: the angle store leaves X alone.
    cpu.x.set(moved_y < centre_y);
    cpu.flags_move(START_ANGLE);

    cpu.charge(70 + 294 + 112 + 56 + 112 + 28 + 28 + 112 + 112);
    cpu.rts()
}
