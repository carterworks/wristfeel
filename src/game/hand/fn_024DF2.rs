use crate::prelude::*;

const WALK_PHASE_BIT: u8 = 0x80;
const PHASE_FRAME_MASK: u16 = 0x7F;
const VELOCITY_CHOICE_MASK: u16 = 3;

pub fn walk_or_stand_by_frame_counter(cpu: &Cpu) -> Next {
    cpu.sync(0x024DF2)?;

    let frame_low = frame_counter_layout::LOW_BYTE.read(FRAME_COUNTER.address);
    let standing = frame_low & WALK_PHASE_BIT == 0;
    if standing {
        object_slot::VELOCITY_X.write(cpu.a[0].long(), 0);
        cpu.flags_move(0u16);
        cpu.charge(112 + 56 + 112 + 112);
        return cpu.rts();
    }

    let phase_frame = FRAME_COUNTER.read() & PHASE_FRAME_MASK;
    cpu.d[0].set_word(phase_frame);
    cpu.flags_move(phase_frame);
    cpu.charge(112 + 70 + 84 + 56);
    if phase_frame != 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let choice = read_word(RANDOM_VALUE.address) & VELOCITY_CHOICE_MASK;
    let table_offset = choice + choice;
    cpu.d[0].set_word(table_offset);
    cpu.x.set(false);
    let velocity = read_word(RANDOM_WALK_VELOCITY_X_TABLE + u32::from(table_offset));
    object_slot::VELOCITY_X.write(cpu.a[0].long(), velocity);
    cpu.flags_move(velocity);
    cpu.charge(56 + 84 + 56 + 28 + 154 + 112);
    cpu.rts()
}
