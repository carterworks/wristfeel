use crate::prelude::*;

const TICK_MASK: u16 = 0xFFF;
const STATE_STEP: u8 = 4;

pub fn object_advance_on_event_latch_tick(cpu: &Cpu) -> Next {
    cpu.sync(0x042D1C)?;

    let latch = LEVEL_EVENT_LATCH.read();
    if latch == 0 {
        cpu.flags_move(latch);
        cpu.charge(70 + 84 + 70 + 112);
        return cpu.rts();
    }

    let tick = FRAME_COUNTER.read() & TICK_MASK;
    cpu.d[0].set_word(tick);
    if tick != 0 {
        cpu.flags_move(tick);
        cpu.charge(70 + 84 + 56 + 84 + 56 + 70 + 112);
        return cpu.rts();
    }

    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    let next_state = state.wrapping_add(STATE_STEP);
    write_byte(object_slot::STATE.of(object), next_state);
    cpu.flags_add(state, STATE_STEP);
    cpu.charge(70 + 84 + 56 + 84 + 56 + 56 + 112 + 112);
    cpu.rts()
}
