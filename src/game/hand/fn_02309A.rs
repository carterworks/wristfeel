use crate::prelude::*;

const ROW_SIZE: u32 = 4;

pub fn routine_1f0_load_counter_pair(cpu: &Cpu) -> Next {
    cpu.sync(0x02309A)?;

    let index = ROUTINE_1F0_PATTERN_INDEX.read();
    let row_offset = u32::from(index) * ROW_SIZE;
    let row = ROUTINE_1F0_COUNTER_PAIR_TABLE + row_offset;
    let first = counter_pair_row::COUNTER_0.read(row);
    GAMEPLAY_SHARED_COUNTER_0.write(first);
    let second = counter_pair_row::COUNTER_1.read(row);
    GAMEPLAY_SHARED_COUNTER_1.write(second);

    cpu.d[1].set_long(row_offset);
    cpu.a[2].set_long(row);
    cpu.flags_move(second);
    // X survives from doubling the offset: an index byte times 4 never carries out of 16 bits.
    cpu.x.set(false);
    cpu.charge(28 + 84 + 28 + 28 + 84 + 140 + 140 + 112);
    cpu.rts()
}
