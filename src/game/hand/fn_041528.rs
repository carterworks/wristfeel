use crate::prelude::*;

const START_ANGLE: u16 = 0x6000;

pub fn orbit_object_offset_down(cpu: &Cpu) -> Next {
    cpu.sync(0x041528)?;

    let radius = cpu.d[3].word();
    let centre_y = cpu.d[6].word();
    let moved = centre_y.wrapping_add(radius);
    cpu.d[6].set_word(moved);
    orbit_object_layout::ANGLE.write(cpu.a[0].long(), START_ANGLE);

    // X keeps the carry of the centre update: the angle store leaves X alone.
    cpu.x.set(moved < centre_y);
    cpu.flags_move(START_ANGLE);

    cpu.charge(70 + 28 + 112 + 112);
    cpu.rts()
}
