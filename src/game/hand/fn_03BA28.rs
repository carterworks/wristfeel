use crate::prelude::*;

const MIRRORED_BIT: u8 = 0x80;

pub fn linked_part_apply_offset(cpu: &Cpu) -> Next {
    cpu.sync(0x03BA28)?;

    let object = cpu.a[0].long();
    let mut offset_x = LINKED_PART_OFFSET_X.read();
    cpu.charge(84 + 112);
    if object_slot::FLAGS.read(object) & MIRRORED_BIT != 0 {
        offset_x = offset_x.wrapping_neg();
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    let x = read_word(object_slot::POSITION_X.of(object));
    write_word(object_slot::POSITION_X.of(object), x.wrapping_add(offset_x));

    // Read only now: the x store above may land on this word.
    let offset_y = LINKED_PART_OFFSET_Y.read();
    let y = read_word(object_slot::POSITION_Y.of(object));
    let moved_y = y.wrapping_add(offset_y);
    write_word(object_slot::POSITION_Y.of(object), moved_y);

    cpu.d[0].set_word(offset_y);
    cpu.flags_add(y, offset_y);
    cpu.charge(112 + 84 + 112 + 112);
    cpu.rts()
}
