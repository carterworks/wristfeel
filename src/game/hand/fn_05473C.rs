use crate::prelude::*;

const LAST_LONG_INDEX: u16 = 0x4E;

pub fn sprite_records_clear(cpu: &Cpu) -> Next {
    cpu.sync(0x05473C)?;

    // lea with an absolute short address sign-extends it into the full 32-bit register.
    cpu.a[1].set_long(short_address(SPRITE_RECORD_BUFFER));
    cpu.d[0].set_long(0);
    cpu.d[7].set_word(LAST_LONG_INDEX);
    cpu.flags_move(LAST_LONG_INDEX);
    cpu.charge(56 + 28 + 56);

    loop {
        cpu.sync(0x054746)?;
        write_long(cpu.a[1].long(), 0);
        cpu.a[1].advance(4);
        cpu.flags_move(0u32);
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(84 + 70);
    }

    SPRITE_RECORD_PARITY.write(0);
    cpu.charge(84 + 98 + 112 + 112);
    cpu.rts()
}
