use crate::prelude::*;

const BUCKET_SHIFT: u16 = 7;
const BUCKET_CAPACITY: u16 = 0x3F;

pub fn object_draw_list_add(cpu: &Cpu) -> Next {
    cpu.sync(0x005324)?;

    let object = cpu.a[0].long();
    let bucket_offset = u16::from(object_slot::LAYER.read(object)) << BUCKET_SHIFT;
    let bucket = short_address(OBJECT_DRAW_BUCKETS).wrapping_add(sign_extended(bucket_offset));
    cpu.a[1].set_long(bucket);
    let count = read_word(bucket);
    cpu.d[0].set_long(u32::from(count));
    cpu.flags_cmp(count, BUCKET_CAPACITY);
    // lsl.w #7 of a zero-extended byte shifts out bit 9, always 0, into X.
    cpu.x.set(false);
    cpu.charge(56 + 28 + 84 + 140 + 56 + 56 + 56);
    if count as i16 >= BUCKET_CAPACITY as i16 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let new_count = count.wrapping_add(1);
    write_word(bucket, new_count);
    let entry_offset = new_count.wrapping_mul(2);
    cpu.d[0].set_long(u32::from(entry_offset));
    let entry = bucket.wrapping_add(sign_extended(entry_offset));
    cpu.a[1].set_long(entry);
    write_word(entry, object as u16);
    cpu.flags_move(object as u16);
    // X is the carry out of add.w d0,d0.
    cpu.x.set(new_count >> 15 != 0);
    cpu.charge(84 + 28 + 56 + 28 + 56 + 56 + 112);
    cpu.rts()
}
