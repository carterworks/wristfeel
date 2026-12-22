use crate::prelude::*;

const FRAME_STEPPED_BIT: u8 = 0x04;

pub fn object_anim_step_looping(cpu: &Cpu) -> Next {
    cpu.sync(0x055EEA)?;
    let object = cpu.a[0].long();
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
    if counted < duration {
        object_slot::FRAME_TIMER.write(object, counted);
        cpu.flags_move(counted);
        cpu.charge(84 + 126 + 84 + 28 + 84 + 70 + 84 + 112);
        return cpu.rts();
    }
    cpu.charge(84 + 126 + 84 + 28 + 84 + 56);
    cpu.sync(0x055EFE)?;

    let object = cpu.a[0].long();
    let record = cpu.a[1].long();
    object_slot::FLAGS.write(object, object_slot::FLAGS.read(object) | FRAME_STEPPED_BIT);
    let index = object_slot::FRAME_INDEX.read(object);
    let mut next_index = index.wrapping_add(1);
    object_slot::FRAME_INDEX.write(object, next_index);
    cpu.flags_add(index, 1);
    cpu.d[0].set_long(0);
    cpu.charge(140 + 112 + 28 + 28 + 84 + 56);
    if next_index >= animation_record::FRAME_COUNT.read(record) {
        object_slot::FRAME_INDEX.write(object, 0);
        next_index = 0;
        cpu.charge(56 + 112 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_long(u32::from(next_index));
    object_slot::FRAME.write(
        object,
        animation_record::FRAMES.read(record.wrapping_add(u32::from(next_index))),
    );
    object_slot::FRAME_TIMER.write(object, 0);
    cpu.flags_move(0u8);
    cpu.charge(154 + 84 + 112);
    cpu.rts()
}
