use crate::prelude::*;

const SEGMENT_ANGLE_MASK: u32 = 0xFF;
const PAIR_SHIFT: u8 = 2;
const SPEED_FRACTION_BITS: u8 = 8;
const SWAP_AXES_BIT: u8 = 0x04;
const NEGATE_FIRST_BIT: u8 = 0x02;
const NEGATE_SECOND_BIT: u8 = 0x01;

fn scale_down(cpu: &Cpu, product: u32) -> u32 {
    let scaled = (product as i32 >> SPEED_FRACTION_BITS) as u32;
    let is_carried = product >> (SPEED_FRACTION_BITS - 1) & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    cpu.n.set(scaled >> 31 != 0);
    cpu.z.set(scaled == 0);
    cpu.v.set(false);
    scaled
}

fn negate(cpu: &Cpu, value: u32) -> u32 {
    let negated = value.wrapping_neg();
    cpu.flags_sub(0, value);
    negated
}

pub fn velocity_from_segment_angle(cpu: &Cpu) -> Next {
    cpu.sync(0x054562)?;

    let pair_offset = (cpu.d[1].long() & SEGMENT_ANGLE_MASK) << PAIR_SHIFT;
    cpu.a[3].set_long(ANGLE_SEGMENT_COS_SIN_TABLE);
    let mut pair_cursor = ANGLE_SEGMENT_COS_SIN_TABLE + pair_offset;
    let cosine = read_word(pair_cursor);
    pair_cursor = pair_cursor.wrapping_add(2);
    let sine = u32::from(read_word(pair_cursor));
    cpu.d[1].set_long(sine);
    cpu.d[3].set_long(cpu.d[3].long().rotate_left(24));
    let speed = cpu.d[3].word();
    let multiply = mulu_extra_cycles(speed);
    let first_product = u32::from(cosine) * u32::from(speed);
    cpu.d[0].set_long(first_product);
    // X comes from the lsl.w #2, which shifts out bit 14 of a byte value: always 0.
    cpu.x.set(false);
    cpu.flags_move(first_product);
    cpu.charge(28 + 112 + 70 + 56 + 98 + 98 + 168 + 266 + 7 * multiply);

    cpu.sync(0x05457C)?;

    let scaled_cosine = (first_product as i32 >> SPEED_FRACTION_BITS) as u32;
    let scaled_sine = scale_down(cpu, sine * u32::from(speed));
    let segment_code = cpu.d[2].byte();
    cpu.z.set(segment_code & SWAP_AXES_BIT == 0);
    cpu.charge(168 + 266 + 7 * multiply + 168 + 70);
    let (mut first, mut second) = if segment_code & SWAP_AXES_BIT != 0 {
        cpu.charge(56 + 42);
        (scaled_sine, scaled_cosine)
    } else {
        cpu.charge(70);
        (scaled_cosine, scaled_sine)
    };
    cpu.d[0].set_long(first);
    cpu.d[1].set_long(second);

    cpu.sync(0x05458A)?;

    cpu.charge(70 + 70);
    if segment_code & NEGATE_FIRST_BIT != 0 {
        first = negate(cpu, first);
        cpu.charge(56 + 42);
    } else {
        cpu.charge(70);
    }
    cpu.z.set(true);
    if segment_code & NEGATE_SECOND_BIT != 0 {
        second = negate(cpu, second);
        cpu.charge(56 + 42);
    } else {
        cpu.charge(70);
    }
    cpu.d[0].set_long(second);
    cpu.d[1].set_long(first);
    cpu.charge(42 + 112);
    cpu.rts()
}
