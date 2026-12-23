use crate::prelude::*;

const ROW_MASK: u8 = 7;

pub fn object_pick_random_timer_limit(cpu: &Cpu) -> Next {
    cpu.sync(0x024BFE)?;

    let random = random_value_layout::HIGH_WORD_LOW_BYTE.read(RANDOM_VALUE.address);
    let row_offset = (random & ROW_MASK) * 2;
    cpu.d[0].set_word(u16::from(row_offset));
    let limit = read_word(RANDOM_TIMER_LIMIT_TABLE + u32::from(row_offset));
    object_slot::TIMER_LIMIT.write(cpu.a[0].long(), limit);
    // X comes from the add.w that doubled the index, which never carries.
    cpu.x.set(false);
    cpu.flags_move(limit);

    cpu.charge(84 + 56 + 28 + 154 + 112);
    cpu.rts()
}
