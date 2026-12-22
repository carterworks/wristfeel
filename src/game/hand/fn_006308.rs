use crate::prelude::*;

const PALETTE_LONGS: u32 = 0x20;

pub fn palette_save(cpu: &Cpu) -> Next {
    cpu.sync(0x006308)?;

    cpu.a[0].set_long(short_address(PALETTE_BUFFER));
    cpu.a[1].set_long(short_address(PALETTE_SAVED_COPY));
    cpu.d[0].set_long(PALETTE_LONGS - 1);
    cpu.flags_move(cpu.d[0].long());
    cpu.charge(56 + 56 + 28);

    loop {
        cpu.sync(0x006312)?;
        let colours = read_long(cpu.a[0].long());
        write_long(cpu.a[1].long(), colours);
        cpu.a[0].advance(4);
        cpu.a[1].advance(4);
        cpu.flags_move(colours);

        let remaining = cpu.d[0].word().wrapping_sub(1);
        cpu.d[0].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(140 + 70);
    }

    cpu.charge(140 + 98 + 112);
    cpu.rts()
}
