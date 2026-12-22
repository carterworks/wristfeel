use crate::prelude::*;

const WRAP_CHILDREN: u8 = 0x01;
const HIDDEN: u8 = 0x02;
const WRAP_LEFT_LIMIT: i16 = -0x28;
const WRAP_RIGHT_LIMIT: i16 = 0x168;
const WRAP_SPAN: i16 = 0x190;
const HIDE_LEFT_LIMIT: i16 = -0x20;
const HIDE_RIGHT_LIMIT: u16 = 0x160;

pub fn level_object_slot_46_child_wrap_or_hide_x(cpu: &Cpu) -> Next {
    cpu.sync(0x05DBC2)?;

    let object = cpu.a[0].long();
    let parent = sign_extended(object_slot::SPRITE_RECORD.read(object));
    cpu.a[2].set_long(parent);
    let mode = level_object_slot_46_object::CHILD_MODE_BITS.read(parent);
    cpu.charge(84 + 112);

    if mode & WRAP_CHILDREN != 0 {
        object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) & !HIDDEN);
        let mut x = level_object::X.read(object) as i16;
        cpu.charge(84 + 140 + 84 + 56);
        if x > WRAP_LEFT_LIMIT {
            cpu.charge(70);
        } else {
            let wrapped = x.wrapping_add(WRAP_SPAN);
            cpu.x
                .set((i32::from(x as u16) + i32::from(WRAP_SPAN)) >> 16 != 0);
            x = wrapped;
            cpu.charge(56 + 56);
        }
        cpu.charge(56);
        if x < WRAP_RIGHT_LIMIT {
            cpu.charge(70);
        } else {
            cpu.x.set((x as u16) < WRAP_SPAN as u16);
            x = x.wrapping_sub(WRAP_SPAN);
            cpu.charge(56 + 56);
        }
        cpu.d[1].set_word(x as u16);
        level_object::X.write(object, x as u16);
        cpu.flags_move(x as u16);
        cpu.charge(84 + 112);
        return cpu.rts();
    }

    cpu.z.set(true);
    cpu.charge(70);
    cpu.sync(0x05DBF4)?;
    let flags = object_slot::FLAGS.read(object) & !HIDDEN;
    object_slot::FLAGS.write(object, flags);
    let x = level_object::X.read(object);
    cpu.d[1].set_word(x);
    cpu.charge(140 + 84 + 56);
    let hide_left = (x as i16) <= HIDE_LEFT_LIMIT;
    if hide_left {
        cpu.charge(56 + 140);
    } else {
        cpu.charge(70);
    }
    cpu.charge(56);
    let hide_right = x as i16 >= HIDE_RIGHT_LIMIT as i16;
    if hide_right {
        cpu.charge(56 + 140);
    } else {
        cpu.charge(70);
    }
    if hide_left || hide_right {
        object_slot::FLAGS.write(object, flags | HIDDEN);
    }
    cpu.flags_cmp(x, HIDE_RIGHT_LIMIT);
    if hide_right {
        // Z is the bit test of the last bset, which sees the bit the first bset may have set.
        cpu.z.set(!hide_left);
    }
    cpu.charge(112);
    cpu.rts()
}
