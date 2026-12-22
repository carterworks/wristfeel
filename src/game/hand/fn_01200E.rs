use crate::prelude::*;

const LOWEST_VISIBLE_SCREEN_Y: u16 = 0xE0;
const PHASE_MASK: u8 = 0x03;
const CHOICE_BIT: u8 = 0x01;
const PALETTE_LONGS: u16 = 16;
const LONG_BYTES: u32 = 4;

pub fn kill_line_palette_step(cpu: &Cpu) -> Next {
    cpu.sync(0x01200E)?;

    let screen_y = KILL_LINE_SCREEN_Y.read();
    cpu.flags_cmp(screen_y, LOWEST_VISIBLE_SCREEN_Y);
    if screen_y as i16 >= LOWEST_VISIBLE_SCREEN_Y as i16 {
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }

    let phase = SPRITE_LIST2_PHASE_TIMER.read();
    let counted = phase.wrapping_add(1);
    SPRITE_LIST2_PHASE_TIMER.write(counted);
    cpu.flags_add(phase, 1);
    let masked = counted & PHASE_MASK;
    SPRITE_LIST2_PHASE_TIMER.write(masked);
    cpu.flags_move(masked);
    cpu.charge(112 + 56 + 112 + 140);
    if masked != 0 {
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let mut source = KILL_LINE_PALETTE_EVEN_TABLE;
    let choice = KILL_LINE_PALETTE_CHOICE.read();
    KILL_LINE_PALETTE_CHOICE.write(choice ^ CHOICE_BIT);
    cpu.z.set(choice & CHOICE_BIT == 0);
    cpu.charge(56 + 84 + 140);
    if choice & CHOICE_BIT != 0 {
        source = KILL_LINE_PALETTE_ODD_TABLE;
        cpu.charge(56 + 84);
    } else {
        cpu.charge(70);
    }
    cpu.a[0].set_long(source);
    cpu.a[1].set_long(short_address(HINT_PALETTE_BUFFER));
    cpu.d[0].set_word(PALETTE_LONGS - 1);
    cpu.flags_move(PALETTE_LONGS - 1);
    cpu.charge(56 + 56);

    loop {
        cpu.sync(0x01203E)?;
        let value = read_long(cpu.a[0].long());
        cpu.a[0].advance(LONG_BYTES);
        write_long(cpu.a[1].long(), value);
        cpu.a[1].advance(LONG_BYTES);
        cpu.flags_move(value);
        let remaining = cpu.d[0].word().wrapping_sub(1);
        cpu.d[0].set_word(remaining);
        if remaining == 0xFFFF {
            cpu.charge(140 + 98);
            break;
        }
        cpu.charge(140 + 70);
    }
    cpu.charge(112);
    cpu.rts()
}
