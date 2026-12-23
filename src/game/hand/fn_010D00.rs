use crate::prelude::*;

const COUNTER_0_START: u16 = 9;
const COUNTER_1_START: u16 = 7;
const TIMER_HIGH_BYTE: u8 = 0x28;

pub fn gameplay_b_shared_counters_mode_1_init(cpu: &Cpu) -> Next {
    cpu.sync(0x010D00)?;

    GAMEPLAY_SHARED_COUNTER_0.write(COUNTER_0_START);
    GAMEPLAY_SHARED_COUNTER_1.write(COUNTER_1_START);
    write_byte(LEVEL_EFFECT_TIMER.address, TIMER_HIGH_BYTE);
    level_effect_timer_layout::LOW_BYTE.write(LEVEL_EFFECT_TIMER.address, 0);
    cpu.flags_move(0u8);

    cpu.charge(70 + 4 * 112 + 112);
    cpu.rts()
}
