use crate::prelude::*;

/// muls.w takes 2 extra cycles for each 01 or 10 bit pair in its source with a 0 appended below bit
/// 0.
fn muls_clocks(source: u16) -> i32 {
    let mut transitions: i32 = 0;
    let mut pairs = (u32::from(source) << 1 ^ u32::from(source)) & 0xFFFF;
    while pairs != 0 {
        transitions += 1;
        pairs &= pairs.wrapping_sub(1);
    }
    266 + transitions * 2 * 7
}

fn square(value: i16) -> u32 {
    (value as u32).wrapping_mul(value as u32)
}

pub fn squared_distance(cpu: &Cpu) -> Next {
    cpu.sync(0x057270)?;

    let dx = (cpu.d[1].word() as i16).wrapping_sub(cpu.d[3].word() as i16);
    let dy = (cpu.d[2].word() as i16).wrapping_sub(cpu.d[4].word() as i16);
    // X survives from the sub.w of the y coordinates: muls leaves it alone.
    cpu.x.set(cpu.d[2].word() < cpu.d[4].word());
    let dx_squared = square(dx);
    cpu.d[1].set_long(dx_squared);
    cpu.d[2].set_word(dy as u16);
    cpu.flags_move(dx_squared);
    let multiply_x = i64::from(muls_clocks(dx as u16));
    cpu.charge(28 + 28 + multiply_x);
    cpu.sync(0x057276)?;

    let dy = cpu.d[2].word() as i16;
    let dy_squared = square(dy);
    let distance_squared = cpu.d[1].long().wrapping_add(dy_squared);
    cpu.flags_add(cpu.d[1].long(), dy_squared);
    cpu.d[1].set_long(distance_squared);
    cpu.d[2].set_long(dy_squared);
    let multiply_y = i64::from(muls_clocks(dy as u16));
    cpu.charge(multiply_y + 56 + 112);
    cpu.rts()
}
