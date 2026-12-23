use crate::prelude::*;

const ANGLE_MASK: u16 = 0xFF;
const QUARTER_TURN_BYTES: u16 = 0x80;
const WHOLE_PART_MASK: u32 = 0xFFFF_FF00;
const ROUND_TOWARD_ZERO: u32 = 0x100;
const FRACTION_BITS: u32 = 8;

fn scale(cpu: &Cpu, index: u16) -> i32 {
    let unit = read_word(SINE_TABLE + u32::from(index)) as i16;
    let factor = cpu.d[5].word();
    let product = i32::from(unit) * i32::from(factor as i16);
    cpu.flags_move(product as u32);
    let multiply = muls_extra_cycles(factor);
    cpu.charge(98 + 266 + 7 * multiply);
    product
}

/// Returns a negative product rounded so that dropping its fraction rounds it toward zero.
fn round_up(cpu: &Cpu, product: i32) -> i32 {
    cpu.charge(28);
    if product as u8 == 0 {
        cpu.flags_move(0u8);
        cpu.charge(70);
        return product;
    }
    let whole = product as u32 & WHOLE_PART_MASK;
    cpu.flags_add(whole, ROUND_TOWARD_ZERO);
    cpu.charge(56 + 56 + 112);
    whole.wrapping_add(ROUND_TOWARD_ZERO) as i32
}

fn drop_fraction(cpu: &Cpu, product: i32) -> u32 {
    let whole = (product >> FRACTION_BITS) as u32;
    cpu.flags_move(whole);
    let is_carried = product >> (FRACTION_BITS - 1) & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    whole
}

pub fn sine_scaled(cpu: &Cpu) -> Next {
    cpu.sync(0x0065D8)?;

    let object = cpu.a[0].long();
    let mode = player_object_layout::INTERACTION_MODE.read(object);
    cpu.d[5].set_long(u32::from(mode));
    let cosine_index = (cpu.d[0].word() & ANGLE_MASK) * 2 + QUARTER_TURN_BYTES;
    cpu.d[0].set_word(cosine_index);
    cpu.x.set(false);
    cpu.charge(28 + 84 + 56 + 28 + 56);
    let mut cosine = scale(cpu, cosine_index);
    cpu.d[1].set_long(cosine as u32);
    if cosine < 0 {
        cpu.charge(56);
        cpu.sync(0x0065F0)?;
        cosine = round_up(cpu, cosine);
        cpu.d[1].set_long(cosine as u32);
    } else {
        cpu.charge(70);
    }

    cpu.sync(0x0065FE)?;
    cpu.d[1].set_long(drop_fraction(cpu, cosine));
    let sine_index = cosine_index - QUARTER_TURN_BYTES;
    cpu.d[0].set_word(sine_index);
    cpu.x.set(false);
    cpu.charge(56 + 112 + 56);
    let mut sine = scale(cpu, sine_index);
    cpu.d[2].set_long(sine as u32);
    if sine < 0 {
        cpu.charge(56);
        cpu.sync(0x00660C)?;
        sine = round_up(cpu, sine);
        cpu.d[2].set_long(sine as u32);
    } else {
        cpu.charge(70);
    }

    cpu.sync(0x00661A)?;
    cpu.d[2].set_long(drop_fraction(cpu, sine));
    cpu.charge(56 + 112 + 112);
    cpu.rts()
}
