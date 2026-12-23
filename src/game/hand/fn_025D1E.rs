use crate::prelude::*;

const OFFSET_X: i8 = -8;
const HEIGHT_ABOVE_PARENT: u16 = 0x1E;
const MIRROR_BIT: u8 = 0x80;

pub fn object_place_above_parent_by_parent_mirror(cpu: &Cpu) -> Next {
    cpu.sync(0x025D1E)?;

    let object = cpu.a[0].long();
    let parent = cpu.a[5].long();
    let mut offset_x = OFFSET_X as u16;
    cpu.charge(56 + 112 + 84 + 84 + 84 + 56 + 84 + 112);
    if object_slot::FLAGS.read(parent) & MIRROR_BIT != 0 {
        offset_x = offset_x.wrapping_neg();
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }

    write_word(
        object_slot::POSITION_X.of(object),
        read_word(object_slot::POSITION_X.of(parent)).wrapping_add(offset_x),
    );
    let parent_y = read_word(object_slot::POSITION_Y.of(parent));
    let y = parent_y.wrapping_sub(HEIGHT_ABOVE_PARENT);
    cpu.d[0].set_word(y);
    cpu.flags_sub(parent_y, HEIGHT_ABOVE_PARENT);
    write_word(object_slot::POSITION_Y.of(object), y);
    cpu.flags_move(y);
    cpu.rts()
}
