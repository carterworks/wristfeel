use crate::prelude::*;

const BLINK_BIT: u8 = 0x02;

pub fn object_blink_update(cpu: &Cpu) -> Next {
    cpu.sync(0x01045A)?;

    let object = cpu.a[0].long();
    let blink_mask = object_slot::BLINK_MASK.read(object);
    let blink_frame = FRAME_COUNTER.read() & blink_mask;
    cpu.d[0].set_word(blink_mask);
    cpu.d[1].set_word(blink_frame);
    cpu.flags_move(blink_frame);

    let slot_flags = object_slot::FLAGS.read(object);
    // bset/bclr set Z from the bit's old value, which the logic helper cannot express; N stays from
    // the and.
    cpu.z.set(slot_flags & BLINK_BIT == 0);
    if blink_frame == 0 {
        object_slot::FLAGS.write(object, slot_flags & !BLINK_BIT);
        cpu.charge(84 + 84 + 28 + 70 + 140 + 112);
    } else {
        object_slot::FLAGS.write(object, slot_flags | BLINK_BIT);
        cpu.charge(84 + 84 + 28 + 56 + 140 + 70 + 112);
    }
    cpu.rts()
}
