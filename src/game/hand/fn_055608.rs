use crate::prelude::*;

const SAVED_COPY_DISTANCE: u32 = 0x80;

pub fn palette_save_and_clear_at_a2(cpu: &Cpu) -> Next {
    cpu.sync(0x055608)?;

    cpu.a[3].set_long(cpu.a[2].long().wrapping_add(SAVED_COPY_DISTANCE));
    cpu.charge(28 + 112);

    loop {
        cpu.sync(0x055610)?;
        write_long(cpu.a[3].long(), read_long(cpu.a[2].long()));
        cpu.a[3].advance(4);
        write_long(cpu.a[2].long(), 0);
        cpu.a[2].advance(4);
        cpu.flags_move(0u32);

        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(140 + 140 + 70);
    }

    cpu.charge(140 + 140 + 98 + 112);
    cpu.rts()
}
