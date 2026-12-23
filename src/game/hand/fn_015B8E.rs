use crate::prelude::*;

const LAST_SLOT_INDEX: u32 = 5;

pub fn level_object_slots_clear_handlers(cpu: &Cpu) -> Next {
    cpu.sync(0x015B8E)?;

    // lea with an absolute short address sign-extends it into the full 32-bit register.
    cpu.a[1].set_long(short_address(LEVEL_OBJECT_SLOTS));
    cpu.d[7].set_long(LAST_SLOT_INDEX);
    cpu.d[0].set_long(0);
    cpu.flags_move(0u32);
    cpu.charge(56 + 28 + 28);

    loop {
        cpu.sync(0x015B96)?;
        level_object::HANDLER.write(cpu.a[1].long(), 0);
        cpu.a[1].advance(LEVEL_OBJECT_SIZE);
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(56 + 56 + 70);
    }

    cpu.charge(56 + 56 + 98 + 112);
    cpu.rts()
}
