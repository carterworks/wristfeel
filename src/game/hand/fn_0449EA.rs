use crate::prelude::*;

const FORWARD_ANGLE_OFFSET: u16 = 0x2D;
const BACKWARD_ANGLE_OFFSET: u16 = 0x53;
const ANGLE_INDEX_MASK: u16 = 0x01FE;
const QUARTER_TURN_BYTES: u32 = 0x80;
const ARM_LENGTH: u32 = 0x12;
const ARM_LENGTH_MULTIPLY_CLOCKS: i64 = 294 + 56;
const FRACTION_BITS: u8 = 8;
const SIDE_OFFSET: u16 = 8;
const DROP_OFFSET: u16 = 0x10;

fn arm_offset(cpu: &Cpu, product: u32) -> u32 {
    let offset = (product as i32 >> FRACTION_BITS) as u32;
    cpu.flags_move(offset);
    let is_carried = product >> (FRACTION_BITS - 1) & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    offset
}

pub fn swing_arm_place_object(cpu: &Cpu) -> Next {
    cpu.sync(0x0449EA)?;

    let angle = SWING_ARM_ANGLE.read();
    cpu.charge(84);
    let offset = if (angle as i16) < 0 {
        cpu.charge(70 + 56);
        BACKWARD_ANGLE_OFFSET
    } else {
        cpu.charge(56 + 56 + 70);
        FORWARD_ANGLE_OFFSET
    };
    let turned = angle.wrapping_add(offset);
    cpu.d[0].set_word(turned);
    cpu.flags_add(angle, offset);

    cpu.sync(0x0449FA)?;
    let doubled = turned.wrapping_add(turned);
    cpu.flags_add(turned, turned);
    let index = doubled & ANGLE_INDEX_MASK;
    cpu.d[0].set_word(index);
    cpu.a[1].set_long(SINE_TABLE + QUARTER_TURN_BYTES);
    let sine = read_word(SINE_TABLE + u32::from(index));
    let cosine = read_word(cpu.a[1].long().wrapping_add(u32::from(index)));
    cpu.d[4].set_long(u32::from(sine));
    let cosine_product = sign_extended(cosine).wrapping_mul(ARM_LENGTH);
    cpu.d[3].set_long(cosine_product);
    cpu.flags_move(cosine_product);
    cpu.charge(28 + 56 + 28 + 28 + 84 + 98 + 98 + ARM_LENGTH_MULTIPLY_CLOCKS);

    cpu.sync(0x044A16)?;
    let sine_product = sign_extended(cpu.d[4].word()).wrapping_mul(ARM_LENGTH);
    cpu.d[3].set_long(arm_offset(cpu, cpu.d[3].long()));
    cpu.d[4].set_long(arm_offset(cpu, sine_product));
    let pivot_x = SWING_ARM_PIVOT_X.read();
    cpu.d[1].set_word(pivot_x);
    cpu.charge(ARM_LENGTH_MULTIPLY_CLOCKS + 56 + 112 + 56 + 112 + 84 + 84);
    let side_x;
    if (SWING_ARM_ANGLE.read() as i16) < 0 {
        side_x = pivot_x.wrapping_sub(SIDE_OFFSET);
        cpu.flags_sub(pivot_x, SIDE_OFFSET);
        cpu.charge(70 + 28);
    } else {
        cpu.flags_move(SWING_ARM_ANGLE.read());
        cpu.charge(56);

        cpu.sync(0x044A28)?;
        side_x = pivot_x.wrapping_add(SIDE_OFFSET);
        cpu.flags_add(pivot_x, SIDE_OFFSET);
        cpu.charge(28 + 70);
    }
    cpu.d[1].set_word(side_x);

    cpu.sync(0x044A2E)?;
    let pivot_y = SWING_ARM_PIVOT_Y.read();
    let x = side_x.wrapping_sub(cpu.d[3].word());
    let y = pivot_y
        .wrapping_add(DROP_OFFSET)
        .wrapping_sub(cpu.d[4].word());
    cpu.d[1].set_word(x);
    cpu.d[2].set_word(y);
    cpu.flags_sub(pivot_y.wrapping_add(DROP_OFFSET), cpu.d[4].word());
    write_word(object_slot::POSITION_X.of(cpu.a[0].long()), x);
    write_word(object_slot::POSITION_Y.of(cpu.a[0].long()), y);
    cpu.flags_move(y);
    cpu.charge(84 + 56 + 28 + 28 + 84 + 84 + 112);
    cpu.rts()
}
