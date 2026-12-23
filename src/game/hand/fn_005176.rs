use crate::prelude::*;

const ANIMATION_ENDED_BIT: u8 = 0x04;

pub fn object_anim_update(cpu: &Cpu) -> Next {
    cpu.sync(0x005176)?;

    let object = cpu.a[0].long();
    let animation = object_slot::ANIMATION.read(object);
    cpu.d[0].set_word(animation);
    let record = cpu.a[1].long().wrapping_add(sign_extended(read_word(
        cpu.a[1].long().wrapping_add(sign_extended(animation)),
    )));
    cpu.a[1].set_long(record);

    if animation_record::FRAME_COUNT.read(record) == 0 {
        object_slot::FRAME_INDEX.write(object, 0);
        let frame = animation_record::FRAMES.read(record);
        object_slot::FRAME.write(object, frame);
        cpu.flags_move(frame);
        cpu.charge(84 + 126 + 56 + 70 + 112 + 140 + 112);
        return cpu.rts();
    }

    let timer = object_slot::FRAME_TIMER.read(object).wrapping_add(1);
    // X is the carry out of addq.b; it is 0 unless the timer wrapped from 0xFF.
    cpu.x.set(timer == 0);
    let duration = animation_record::FRAME_DURATION.read(record);
    cpu.charge(84 + 126 + 56 + 56 + 84 + 28 + 84);
    if timer < duration {
        cpu.flags_cmp(timer, duration);
        cpu.d[0].set_byte(timer);
        cpu.charge(70);
    } else {
        let index = object_slot::FRAME_INDEX.read(object);
        object_slot::FRAME_INDEX.write(object, index.wrapping_add(1));
        cpu.x.set(index == 0xFF);
        cpu.d[0].set_long(0);
        cpu.flags_move(0u32);
        cpu.charge(56 + 112 + 28);
    }

    cpu.sync(0x005194)?;
    object_slot::FRAME_TIMER.write(object, cpu.d[0].byte());
    let index = object_slot::FRAME_INDEX.read(object);
    cpu.d[0].set_long(u32::from(index));
    let frame_count = animation_record::FRAME_COUNT.read(record);
    if index < frame_count {
        let frame = animation_record::FRAMES.read(record.wrapping_add(u32::from(index)));
        object_slot::FRAME.write(object, frame);
        cpu.flags_move(frame);
        cpu.charge(84 + 28 + 84 + 56 + 70 + 154 + 112);
        return cpu.rts();
    }

    object_slot::FRAME_INDEX.write(object, 0);
    cpu.d[0].set_long(0);
    object_slot::FLAGS.write(
        object,
        object_slot::FLAGS.read(object) | ANIMATION_ENDED_BIT,
    );
    let first_frame = animation_record::FRAMES.read(record);
    object_slot::FRAME.write(object, first_frame);
    cpu.flags_move(first_frame);
    cpu.charge(84 + 28 + 84 + 56 + 56 + 112 + 28 + 140 + 154 + 112);
    cpu.rts()
}
