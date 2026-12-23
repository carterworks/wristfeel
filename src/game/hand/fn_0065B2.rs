use crate::prelude::*;

const EMPTY_SEED_REPLACEMENT: u32 = 0x2A6D_365A;

pub fn random_next_b(cpu: &Cpu) -> Next {
    cpu.sync(0x0065B2)?;

    let mut seed = RANDOM_SEED_B.read();
    cpu.charge(112);
    if seed != 0 {
        cpu.charge(70);
    } else {
        seed = EMPTY_SEED_REPLACEMENT;
        cpu.charge(56 + 84);
    }

    let times_five = (seed << 2).wrapping_add(seed);
    let product = (times_five << 3).wrapping_add(seed);
    let low = product as u16;
    let high = (product >> 16) as u16;
    let folded = u32::from(low.wrapping_add(high));
    cpu.flags_add(low, high);
    cpu.d[0].set_long(seed & 0xFFFF_0000 | folded);
    let next_seed = folded << 16 | u32::from(low);
    cpu.d[1].set_long(next_seed);
    RANDOM_SEED_B.write(next_seed);
    cpu.flags_move(next_seed);

    cpu.charge(28 + 56 + 28 + 56 + 56 + 42 + 56 + 28 + 28 + 28 + 28 + 28 + 112 + 112);
    cpu.rts()
}
