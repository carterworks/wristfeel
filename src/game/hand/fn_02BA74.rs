use crate::prelude::*;

const ANIMATION_ENDED_BIT: u8 = 0x04;
const KEPT_FLAG_BITS: u8 = 0x3F;
const MIRROR_BIT: u8 = 0x80;
const VERTICAL_FLIP_BIT: u8 = 0x40;

pub fn object_anim_step_with_flip(cpu: &Cpu) -> Next {
    cpu.sync(0x02BA74)?;
    let mut object = cpu.a[0].long();
    let animation = object_slot::ANIMATION.read(object);
    let animation_entry = cpu.a[1].long().wrapping_add(sign_extended(animation));
    let record = cpu.a[1]
        .long()
        .wrapping_add(sign_extended(read_word(animation_entry)));
    cpu.a[1].set_long(record);
    let timer = object_slot::FRAME_TIMER.read(object);
    let counted = timer.wrapping_add(1);
    cpu.flags_add(timer, 1);
    cpu.d[0].set_word(animation & 0xFF00 | u16::from(counted));
    let duration = animation_record::FRAME_DURATION.read(record);
    cpu.flags_cmp(counted, duration);
    cpu.charge(84 + 126 + 84 + 28 + 84);
    if counted < duration {
        cpu.charge(70);
    } else {
        cpu.charge(56);
        cpu.sync(0x02BA88)?;
        object = cpu.a[0].long();
        let index = object_slot::FRAME_INDEX.read(object);
        let next_index = index.wrapping_add(1);
        object_slot::FRAME_INDEX.write(object, next_index);
        cpu.flags_add(index, 1);
        cpu.d[0].set_long(0);
        cpu.charge(112 + 28);
    }
    object_slot::FRAME_TIMER.write(object, cpu.d[0].byte());
    let frame_index = object_slot::FRAME_INDEX.read(object);
    cpu.d[0].set_long(u32::from(frame_index));
    let frame_count = animation_record::FRAME_COUNT.read(cpu.a[1].long());
    cpu.flags_cmp(frame_index, frame_count);
    cpu.charge(84 + 28 + 84 + 56);
    if frame_index < frame_count {
        cpu.charge(70);
    } else {
        object_slot::FRAME_INDEX.write(object, 0);
        cpu.d[0].set_long(0);
        let flags = object_slot::FLAGS.read(object);
        cpu.flags_move(0u32);
        cpu.z.set(flags & ANIMATION_ENDED_BIT == 0);
        object_slot::FLAGS.write(object, flags | ANIMATION_ENDED_BIT);
        cpu.charge(56 + 112 + 28 + 140);
    }
    cpu.sync(0x02BAA8)?;

    let mut object = cpu.a[0].long();
    let frame_entry =
        animation_record::FRAMES.of(cpu.a[1].long().wrapping_add(sign_extended(cpu.d[0].word())));
    let frame = read_byte(frame_entry);
    object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) & KEPT_FLAG_BITS);
    let base_flip = flipped_animation_object::BASE_FLIP.read(object);
    cpu.d[1].set_byte(base_flip);
    let oriented = object_slot::FLAGS.read(object) | base_flip;
    object_slot::FLAGS.write(object, oriented);
    cpu.flags_move(oriented);
    cpu.z.set(frame & MIRROR_BIT == 0);
    cpu.d[0].set_byte(frame & !MIRROR_BIT);
    cpu.charge(98 + 140 + 84 + 112 + 84);
    if frame & MIRROR_BIT != 0 {
        cpu.charge(56);
        cpu.sync(0x02BAC0)?;
        object = cpu.a[0].long();
        let flags = object_slot::FLAGS.read(object);
        object_slot::FLAGS.write(object, flags ^ MIRROR_BIT);
        cpu.charge(140);
    } else {
        cpu.charge(70);
    }
    let flipped_frame = cpu.d[0].byte();
    cpu.d[0].set_byte(flipped_frame & !VERTICAL_FLIP_BIT);
    cpu.charge(84);
    if flipped_frame & VERTICAL_FLIP_BIT != 0 {
        let flags = object_slot::FLAGS.read(object);
        object_slot::FLAGS.write(object, flags ^ VERTICAL_FLIP_BIT);
        cpu.charge(56 + 140);
    } else {
        cpu.charge(70);
    }
    let shown_frame = cpu.d[0].byte();
    object_slot::FRAME.write(object, shown_frame);
    cpu.flags_move(shown_frame);
    cpu.charge(84 + 112);
    cpu.rts()
}
