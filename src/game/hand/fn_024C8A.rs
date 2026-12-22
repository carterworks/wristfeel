use crate::prelude::*;

const MIRRORED: u8 = 0x80;

pub fn object_place_linked_by_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x024C8A)?;

    let object = cpu.a[0].long();
    let frame = u32::from(object_slot::FRAME.read(object));
    let linked = sign_extended(object_slot::NEXT.read(object));
    cpu.a[1].set_long(linked);
    let index = frame + frame;
    cpu.d[0].set_long(index);

    object_slot::ROUTINE.write(
        linked,
        read_word(LINKED_OBJECT_ROUTINE_BY_FRAME_TABLE + index),
    );
    level_object::X.write(linked, level_object::X.read(object));
    level_object::Y.write(linked, level_object::Y.read(object));
    let mut x_offset = read_word(LINKED_OBJECT_X_OFFSET_BY_FRAME_TABLE + index);
    let y_offset = read_word(LINKED_OBJECT_Y_OFFSET_BY_FRAME_TABLE + index);
    cpu.flags_move(y_offset);
    // add.w d0,d0 doubled a byte, so its carry, kept in X, is clear.
    cpu.x.set(false);
    let flags = object_slot::FLAGS.read(object);
    cpu.z.set(flags & MIRRORED == 0);
    cpu.charge(28 + 84 + 84 + 28 + 126 + 140 + 140 + 98 + 98 + 112);
    if flags & MIRRORED != 0 {
        let negated = x_offset.wrapping_neg();
        cpu.flags_sub(0, x_offset);
        x_offset = negated;
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_word(x_offset);
    cpu.d[2].set_word(y_offset);

    cpu.sync(0x024CB8)?;
    let x = level_object::X.read(linked);
    let moved_x = x.wrapping_add(x_offset);
    level_object::X.write(linked, moved_x);
    let y = level_object::Y.read(linked);
    let moved_y = y.wrapping_add(y_offset);
    level_object::Y.write(linked, moved_y);
    cpu.flags_add(y, y_offset);
    cpu.charge(112 + 112 + 112);
    cpu.rts()
}
