use crate::prelude::*;

const PHASE_MASK: u16 = 0x3F;
const PHASES_PER_ENTRY_SHIFT: u8 = 2;

pub fn routine_514_bob_y(cpu: &Cpu) -> Next {
    cpu.sync(0x025A66)?;

    let phase = ROUTINE_514_BOB_PHASE.read().wrapping_add(1) & PHASE_MASK;
    ROUTINE_514_BOB_PHASE.write(phase);
    let entry = phase >> PHASES_PER_ENTRY_SHIFT;
    cpu.d[1].set_word(entry);

    let offset = read_byte(ROUTINE_514_BOB_Y_OFFSET_TABLE + u32::from(entry)) as i8 as u16;
    let base_y = ROUTINE_514_BASE_Y.read();
    let y = base_y.wrapping_add(offset);
    cpu.d[0].set_long(u32::from(y));
    cpu.flags_add(offset, base_y);
    write_word(object_slot::POSITION_Y.of(cpu.a[0].long()), y);
    cpu.flags_move(y);

    cpu.charge(112 + 140 + 84 + 70 + 28 + 98 + 28 + 84 + 84 + 112);
    cpu.rts()
}
