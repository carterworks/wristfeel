use crate::prelude::*;

const MIRRORED: u8 = 0x80;

pub fn routine_5c_place_held_object(cpu: &Cpu) -> Next {
    cpu.sync(0x034178)?;

    let object = cpu.a[0].long();
    let released = routine_5c_object::HELD_OBJECT_RELEASED.read(object);
    cpu.flags_move(released);
    if released != 0 {
        cpu.charge(84 + 70 + 112);
        return cpu.rts();
    }

    let held = sign_extended(routine_5c_object::HELD_OBJECT.read(object));
    cpu.a[1].set_long(held);
    level_object::X.write(held, level_object::X.read(object));
    level_object::Y.write(held, level_object::Y.read(object));
    let index = u32::from(u16::from(object_slot::FRAME.read(object)) * 2);
    let mut x_offset = read_word(ROUTINE_5C_HELD_X_OFFSET_TABLE + index);
    let y_offset = read_word(ROUTINE_5C_HELD_Y_OFFSET_TABLE + index);
    cpu.d[0].set_long(u32::from(y_offset));
    cpu.flags_move(y_offset);
    // add.w d0,d0 doubled a byte, so its carry, kept in X, is clear.
    cpu.x.set(false);
    let flags = object_slot::FLAGS.read(object);
    cpu.z.set(flags & MIRRORED == 0);
    cpu.charge(84 + 56 + 84 + 140 + 140 + 28 + 84 + 28 + 98 + 98 + 112);
    if flags & MIRRORED != 0 {
        let negated = x_offset.wrapping_neg();
        cpu.flags_sub(0, x_offset);
        x_offset = negated;
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_word(x_offset);

    cpu.sync(0x0341A8)?;
    let y = level_object::Y.read(held);
    let moved_y = y.wrapping_add(y_offset);
    level_object::Y.write(held, moved_y);
    cpu.flags_add(y, y_offset);
    let x = level_object::X.read(held);
    let moved_x = x.wrapping_add(x_offset);
    level_object::X.write(held, moved_x);
    cpu.flags_add(x, x_offset);
    cpu.charge(112 + 112 + 112);
    cpu.rts()
}
