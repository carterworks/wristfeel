use crate::prelude::*;

const START_ANGLE: u16 = 0xA000;

pub fn orbit_object_offset_left(cpu: &Cpu) -> Next {
    cpu.sync(0x041538)?;

    let radius = cpu.d[3].word();
    let centre_x = cpu.d[5].word();
    let moved = centre_x.wrapping_sub(radius);
    cpu.d[5].set_word(moved);
    orbit_object_layout::ANGLE.write(cpu.a[0].long(), START_ANGLE);

    // X keeps the borrow of the centre update: the angle store leaves X alone.
    cpu.x.set(centre_x < radius);
    cpu.flags_move(START_ANGLE);

    cpu.charge(70 + 28 + 112 + 112);
    cpu.rts()
}
