use crate::prelude::*;

pub fn surface_object_stand_on_moving_y(cpu: &Cpu) -> Next {
    cpu.sync(0x0272A4)?;

    let object = cpu.a[0].long();
    let line_y = SCENE_3_MOVING_Y.read();
    write_word(object_slot::POSITION_Y.of(object), line_y);
    let bottom_offset = surface_object::BOTTOM_OFFSET.read(object);
    let negated_offset = u16::from(bottom_offset).wrapping_neg();
    let standing_y = line_y.wrapping_add(negated_offset);
    write_word(object_slot::POSITION_Y.of(object), standing_y);

    cpu.d[1].set_long(u32::from(negated_offset));
    cpu.flags_add(line_y, negated_offset);
    cpu.charge(140 + 28 + 84 + 28 + 112 + 112);
    cpu.rts()
}
