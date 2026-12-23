use crate::prelude::*;

const LAST_LONG_PAIR_INDEX: u16 = 0x7D;
const LAYOUT_ENTRY_STRIDE: u32 = 0x1A;
const SPAWN_STATE_STRIDE: u32 = 4;

pub fn level_object_spawn_state_reset(cpu: &Cpu) -> Next {
    cpu.sync(0x0425FE)?;

    // lea with an absolute short address sign-extends it into the full 32-bit register.
    cpu.a[0].set_long(short_address(LEVEL_OBJECT_SPAWN_STATE));
    cpu.d[0].set_long(0);
    cpu.d[7].set_word(LAST_LONG_PAIR_INDEX);
    cpu.flags_move(LAST_LONG_PAIR_INDEX);
    cpu.charge(56 + 28 + 56);

    loop {
        cpu.sync(0x042608)?;
        write_long(cpu.a[0].long(), 0);
        cpu.a[0].advance(4);
        write_long(cpu.a[0].long(), 0);
        cpu.a[0].advance(4);
        cpu.flags_move(0u32);
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            cpu.charge(84 + 84 + 98);
            break;
        }
        cpu.charge(84 + 84 + 70);
    }

    cpu.a[0].set_long(short_address(LEVEL_OBJECT_SPAWN_STATE));
    cpu.charge(56);

    loop {
        cpu.sync(0x042614)?;
        let initial_state = level_layout_entry::INITIAL_SPAWN_STATE.read(cpu.a[3].long());
        write_word(cpu.a[0].long(), initial_state);
        cpu.a[0].advance(SPAWN_STATE_STRIDE);
        cpu.a[3].advance(LAYOUT_ENTRY_STRIDE);
        let next_routine = level_layout_entry::ROUTINE.read(cpu.a[3].long());
        cpu.flags_move(next_routine);
        if next_routine == 0 {
            cpu.charge(112 + 56 + 56 + 56 + 56 + 112);
            break;
        }
        cpu.charge(112 + 56 + 56 + 56 + 70);
    }
    cpu.rts()
}
