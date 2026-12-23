use crate::prelude::*;

const TRAIL_INDEX_MASK: u16 = 7;

pub fn velocity_trail_record(cpu: &Cpu) -> Next {
    cpu.sync(0x03C59E)?;

    let head = VELOCITY_TRAIL_HEAD.read().wrapping_add(1) & TRAIL_INDEX_MASK;
    VELOCITY_TRAIL_HEAD.write(head);
    cpu.x.set(false);

    let entry =
        short_address(VELOCITY_TRAIL).wrapping_add(u32::from(head) * VELOCITY_TRAIL_ENTRY_SIZE);
    let velocity_x = object_slot::VELOCITY_X.read(cpu.a[0].long());
    velocity_trail_entry::VELOCITY_X.write(entry, velocity_x);
    let velocity_y = object_slot::VELOCITY_Y.read(cpu.a[0].long());
    velocity_trail_entry::VELOCITY_Y.write(entry, velocity_y);

    cpu.a[2].set_long(velocity_trail_entry::VELOCITY_Y.of(entry));
    cpu.d[0].set_word(velocity_y);
    cpu.flags_move(velocity_y);
    cpu.charge(56 + 56 + 28 + 56 + 56 + 42 + 28 + 56 + 84 + 56 + 84 + 56 + 112);
    cpu.rts()
}
