use crate::prelude::*;

const RATIO_MASK: u32 = 0xFF;
const AXES_SWAPPED_BIT: u32 = 0x04;
const SECANT_FRACTION_BITS: u8 = 8;

pub fn distance_from_octant_ratio(cpu: &Cpu) -> Next {
    cpu.sync(0x0544EA)?;

    let ratio = cpu.d[1].long() & RATIO_MASK;
    let secant_address = OCTANT_RATIO_SECANT_TABLE + ratio * 2;
    cpu.a[3].set_long(secant_address);
    let secant = read_word(secant_address);
    let major_end;
    let major_start;
    cpu.charge(56 + 56 + 28 + 56 + 28 + 28 + 56 + 70);
    if cpu.d[2].long() & AXES_SWAPPED_BIT != 0 {
        major_end = cpu.d[6].word();
        major_start = cpu.d[4].word();
        cpu.charge(56 + 28 + 28 + 70);
    } else {
        major_end = cpu.d[5].word();
        major_start = cpu.d[3].word();
        cpu.charge(70 + 28 + 28);
    }
    let difference = major_end.wrapping_sub(major_start);
    cpu.flags_sub(major_end, major_start);
    let mut major_distance = difference;
    cpu.charge(28);
    if (difference as i16) < 0 {
        major_distance = difference.wrapping_neg();
        cpu.flags_sub(0, difference);
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    cpu.d[0].set_word(secant);
    cpu.d[1].set_word(major_distance);
    cpu.d[2].set_word(major_start);

    cpu.sync(0x054514)?;

    let product = u32::from(secant) * u32::from(major_distance);
    let distance = product >> SECANT_FRACTION_BITS;
    cpu.d[0].set_long(distance);
    let is_carried = product >> (SECANT_FRACTION_BITS - 1) & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    cpu.n.set(false);
    cpu.z.set(distance == 0);
    cpu.v.set(false);
    // mulu takes 2 more CPU cycles for every 1 bit of its source operand.
    let multiply = mulu_extra_cycles(major_distance);
    cpu.charge(266 + 7 * multiply + 168 + 112);
    cpu.rts()
}
