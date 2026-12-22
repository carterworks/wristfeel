use crate::prelude::*;

const ANIMATION_ENDED_BIT: u8 = 0x04;

pub fn object_anim_step(cpu: &Cpu) -> Next {
    cpu.sync(0x0051C2)?;

    let object = cpu.a[0].long();
    let animation = object_slot::ANIMATION.read(object);
    let record = cpu.a[1].long().wrapping_add(sign_extended(read_word(
        cpu.a[1].long().wrapping_add(sign_extended(animation)),
    )));
    cpu.a[1].set_long(record);

    let timer = object_slot::FRAME_TIMER.read(object).wrapping_add(1);
    // X is the carry out of addq.b; it is 0 unless the timer wrapped from 0xFF.
    cpu.x.set(timer == 0);
    let duration = animation_record::FRAME_DURATION.read(record);
    cpu.charge(84 + 126 + 84 + 28 + 84);
    if timer < duration {
        cpu.flags_cmp(timer, duration);
        cpu.d[0].set_word(animation & 0xFF00 | u16::from(timer));
        cpu.charge(70);
    } else {
        let index = object_slot::FRAME_INDEX.read(object);
        object_slot::FRAME_INDEX.write(object, index.wrapping_add(1));
        cpu.x.set(index == 0xFF);
        cpu.d[0].set_long(0);
        cpu.flags_move(0u32);
        cpu.charge(56 + 112 + 28);
    }

    cpu.sync(0x0051DC)?;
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
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags | ANIMATION_ENDED_BIT);
    cpu.flags_move(0u32);
    cpu.z.set(flags & ANIMATION_ENDED_BIT == 0);
    cpu.charge(84 + 28 + 84 + 56 + 56 + 112 + 28 + 140 + 112);
    cpu.rts()
}
