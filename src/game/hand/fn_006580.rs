use crate::prelude::*;

const DEFAULT_SEED: u32 = 0x2A6D_365A;

pub fn random_next_a(cpu: &Cpu) -> Next {
    cpu.sync(0x006580)?;

    let enabled = RANDOM_ENABLED.read();
    cpu.flags_move(enabled);
    if enabled == 0 {
        cpu.d[0].set_long(0);
        RANDOM_VALUE.write(0);
        cpu.flags_move(0u32);
        cpu.charge(28 + 84 + 70 + 112 + 112);
        return cpu.rts();
    }

    let mut seed = RANDOM_SEED_A.read();
    cpu.flags_move(seed);
    cpu.charge(28 + 84 + 56 + 112);
    if seed == 0 {
        seed = DEFAULT_SEED;
        cpu.flags_move(seed);
        cpu.charge(56 + 84);
    } else {
        cpu.charge(70);
    }
    cpu.d[1].set_long(seed);
    cpu.d[0].set_long(0);

    cpu.sync(0x006594)?;
    let times_five = (seed << 2).wrapping_add(seed);
    let product = (times_five << 3).wrapping_add(seed);
    let low = product as u16;
    let high = product >> 16;
    let folded = u32::from(low.wrapping_add(high as u16));
    // X is the carry out of the add.w that folds the two halves.
    cpu.x.set((u32::from(low) + high) >> 16 != 0);
    let result = seed & 0xFFFF_0000 | folded;
    let next_seed = folded << 16 | u32::from(low);
    cpu.d[0].set_long(result);
    cpu.d[1].set_long(next_seed);
    RANDOM_SEED_A.write(next_seed);
    RANDOM_VALUE.write(result);
    cpu.flags_move(result);
    cpu.charge(28 + 84 + 56 + 98 + 56 + 28 + 28 + 28 + 28 + 28 + 112 + 112 + 112);
    cpu.rts()
}
