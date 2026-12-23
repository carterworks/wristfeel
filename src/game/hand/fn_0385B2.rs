use crate::prelude::*;

const NEXT_STATE_STEP: u8 = 4;
const MIRROR_BIT: u8 = 0x80;
const VERTICAL_VARIANT: u8 = 5;

pub fn routine_4d4_init_pose(cpu: &Cpu) -> Next {
    cpu.sync(0x0385B2)?;
    let object = cpu.a[0].long();
    let state = level_object::STATE.read(object);
    level_object::STATE.write(object, state.wrapping_add(NEXT_STATE_STEP));
    let variant = u16::from(routine_4d4_object::VARIANT.read(object));
    let row_offset = u32::from(variant + variant);
    cpu.flags_add(variant, variant);
    cpu.d[0].set_long(row_offset);
    let row = ROUTINE_4D4_POSE_TABLE + row_offset;
    object_slot::FRAME.write(object, routine_4d4_pose_row::FRAME.read(row));
    cpu.a[1].set_long(routine_4d4_pose_row::MIRRORED.of(row));
    let mirrored = routine_4d4_pose_row::MIRRORED.read(row);
    cpu.flags_move(mirrored);
    cpu.charge(70 + 112 + 28 + 84 + 28 + 84 + 56 + 112 + 56);
    if mirrored != 0 {
        let flags = level_object::FLAGS.read(object);
        cpu.z.set(flags & MIRROR_BIT == 0);
        level_object::FLAGS.write(object, flags | MIRROR_BIT);
        cpu.charge(56 + 140);
    } else {
        cpu.charge(70);
    }
    cpu.sync(0x038634)?;

    let object = cpu.a[0].long();
    let offset_entry = ROUTINE_4D4_OFFSET_TABLE.wrapping_add(sign_extended(cpu.d[0].word()));
    let offset = read_word(offset_entry);
    cpu.d[1].set_word(offset);
    let variant = routine_4d4_object::VARIANT.read(object);
    cpu.flags_cmp(variant, VERTICAL_VARIANT);
    if variant == VERTICAL_VARIANT {
        let y = level_object::Y.read(object);
        let moved_y = y.wrapping_add(offset);
        level_object::Y.write(object, moved_y);
        cpu.flags_add(y, offset);
        cpu.charge(98 + 112 + 70 + 112 + 112);
        return cpu.rts();
    }
    let x = level_object::X.read(object);
    let moved_x = x.wrapping_add(offset);
    level_object::X.write(object, moved_x);
    cpu.flags_add(x, offset);
    cpu.charge(98 + 112 + 56 + 112 + 112);
    cpu.rts()
}
