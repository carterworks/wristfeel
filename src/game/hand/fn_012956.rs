use crate::prelude::*;

const PALETTE_LONGS: u32 = 32;
const FULL_FLASH: u16 = 7;
const WHITE_COLOUR_PAIR: u32 = 0x00EE_EEEE;

fn count_down(cpu: &Cpu) {
    let count = cpu.d[0].word().wrapping_sub(1);
    cpu.d[0].set_word(count);
    if count != 0xFFFF {
        cpu.charge(70);
    } else {
        cpu.charge(98);
    }
}

pub fn palette_flash_restart(cpu: &Cpu) -> Next {
    cpu.sync(0x012956)?;

    // lea of an absolute short address sign-extends it, so a0 and a1 carry the high byte.
    cpu.a[0].set_long(short_address(PALETTE_SAVED_COPY));
    cpu.a[1].set_long(short_address(PALETTE_BUFFER));
    cpu.d[0].set_long(PALETTE_LONGS - 1);
    cpu.flags_move(cpu.d[0].long());
    cpu.charge(56 + 56 + 28);
    for _ in 0..PALETTE_LONGS {
        cpu.sync(0x012960)?;
        let colours = read_long(cpu.a[0].long());
        write_long(cpu.a[1].long(), colours);
        cpu.a[0].advance(4);
        cpu.a[1].advance(4);
        cpu.flags_move(colours);
        cpu.charge(140);
        count_down(cpu);
    }
    PALETTE_FLASH_LEVEL.write(FULL_FLASH);
    cpu.flags_move(FULL_FLASH);
    cpu.a[0].set_long(short_address(PALETTE_BUFFER));
    cpu.a[1].set_long(short_address(PALETTE_SAVED_COPY));
    cpu.d[1].set_long(WHITE_COLOUR_PAIR);
    cpu.d[0].set_long(PALETTE_LONGS - 1);
    cpu.flags_move(cpu.d[0].long());
    cpu.charge(112 + 84 + 56 + 56 + 84 + 28);
    for _ in 0..PALETTE_LONGS {
        cpu.sync(0x00632A)?;
        let colours = read_long(cpu.a[0].long());
        write_long(cpu.a[1].long(), colours);
        cpu.a[1].advance(4);
        write_long(cpu.a[0].long(), WHITE_COLOUR_PAIR);
        cpu.a[0].advance(4);
        cpu.flags_move(WHITE_COLOUR_PAIR);
        cpu.charge(140 + 84);
        count_down(cpu);
    }
    cpu.charge(112);
    cpu.rts()
}
