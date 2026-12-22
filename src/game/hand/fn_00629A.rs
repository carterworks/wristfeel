use crate::prelude::*;

const LAST_LONG_INDEX: u32 = 0x1F;

pub fn hint_palette_save_and_clear(cpu: &Cpu) -> Next {
    cpu.sync(0x00629A)?;

    cpu.d[0].set_long(LAST_LONG_INDEX);
    // lea with an absolute short address sign-extends it into the full 32-bit register.
    cpu.a[0].set_long(short_address(HINT_PALETTE_BUFFER));
    cpu.a[1].set_long(short_address(HINT_PALETTE_SAVED_COPY));
    cpu.flags_move(LAST_LONG_INDEX);
    cpu.charge(28 + 56 + 56);

    loop {
        cpu.sync(0x0062A4)?;
        write_long(cpu.a[1].long(), read_long(cpu.a[0].long()));
        cpu.a[1].advance(4);
        write_long(cpu.a[0].long(), 0);
        cpu.a[0].advance(4);
        cpu.flags_move(0u32);
        let remaining = cpu.d[0].word().wrapping_sub(1);
        cpu.d[0].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(140 + 140 + 70);
    }

    cpu.charge(140 + 140 + 98 + 112);
    cpu.rts()
}
