use crate::prelude::*;

const SCENES_PER_GROUP: u8 = 3;

/// divu for a quotient that fits in 16 bits: 16 cycles of setup, then each of the 15 quotient steps
/// costs 4 when the remainder's top bit is set, else 8, or 6 when that step subtracts.
fn divide_cycles(dividend: u32, divisor: u8) -> i32 {
    let high = u32::from(divisor) << 16;
    let mut remainder = dividend;
    let mut cycles: i32 = 16;
    for _ in 0..15 {
        if remainder & 0x8000_0000 != 0 {
            remainder = (remainder << 1).wrapping_sub(high);
            cycles += 4;
        } else {
            remainder <<= 1;
            cycles += 8;
            if remainder >= high {
                remainder = remainder.wrapping_sub(high);
                cycles -= 2;
            }
        }
    }
    cycles
}

pub fn scene_group_velocity_y_lookup(cpu: &Cpu) -> Next {
    cpu.sync(0x05B48E)?;
    cpu.charge(70);
    cpu.sync(0x05B538)?;

    let scene = SCENE_LOADED_ID.read();
    let group = u16::from(scene / SCENES_PER_GROUP);
    cpu.d[0].set_long(u32::from(group) | u32::from(scene % SCENES_PER_GROUP) << 16);
    cpu.flags_move(group);
    let divide = i64::from(divide_cycles(u32::from(scene), SCENES_PER_GROUP));
    cpu.refresh_skip(112 + 7 * divide);
    cpu.charge(112 + 28 + 7 * divide);
    cpu.sync(0x05B542)?;

    let row_offset = cpu.d[0].word().wrapping_sub(1).wrapping_mul(2);
    // X comes from the add.w doubling group - 1, which carries only when group was 0.
    cpu.x.set(cpu.d[0].word() == 0);
    cpu.d[0].set_word(row_offset);
    let velocity_y =
        read_word(SCENE_GROUP_VELOCITY_Y_TABLE.wrapping_add(sign_extended(row_offset)));
    cpu.d[4].set_long(u32::from(velocity_y));
    cpu.flags_move(velocity_y);
    cpu.charge(28 + 28 + 28 + 98 + 112);
    cpu.rts()
}
