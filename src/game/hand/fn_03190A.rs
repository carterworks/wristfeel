use crate::prelude::*;

const MIRRORED_BIT: u8 = 0x01;

pub fn hop_object_set_velocity_by_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x03190A)?;

    let object = cpu.a[0].long();
    let frame_index = u16::from(object_slot::FRAME_INDEX.read(object));
    let entry = u32::from(frame_index * 2);
    cpu.d[0].set_long(entry);
    cpu.flags_add(frame_index, frame_index);

    let velocity_x = read_word(HOP_VELOCITY_X_TABLE + entry);
    object_slot::VELOCITY_X.write(object, velocity_x);
    if velocity_x != 0 {
        cpu.charge(28 + 84 + 28 + 154 + 70);
    } else {
        level_object::Y.write(object, hop_object::REST_Y.read(object));
        cpu.charge(28 + 84 + 28 + 154 + 56 + 140);
    }
    let velocity_y = read_word(HOP_VELOCITY_Y_TABLE + entry);
    object_slot::VELOCITY_Y.write(object, velocity_y);
    cpu.flags_move(velocity_y);

    let direction_flags = hop_object::DIRECTION_FLAGS.read(object);
    cpu.z.set(direction_flags & MIRRORED_BIT == 0);
    if direction_flags & MIRRORED_BIT != 0 {
        let mirrored = velocity_x.wrapping_neg();
        object_slot::VELOCITY_X.write(object, mirrored);
        cpu.flags_sub(0, velocity_x);
        cpu.charge(154 + 112 + 56 + 112 + 112);
    } else {
        cpu.charge(154 + 112 + 70 + 112);
    }
    cpu.rts()
}
