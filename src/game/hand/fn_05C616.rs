use crate::prelude::*;

const WAVE_ENABLED_BIT: u8 = 0x01;
const WAVE_TIMER_RELOAD: u16 = 3;
const LAST_WAVE_STEP: u16 = 0x17;
const LAST_RISING_STEP: i16 = 0x0B;
const WAVE_ROW_SHIFT: u8 = 5;
const PALETTE_LINE_BYTES: u32 = 0x20;
const PALETTE_LINE_COLOURS: u32 = 16;

pub fn palette_line1_wave_step(cpu: &Cpu) -> Next {
    cpu.sync(0x05C616)?;

    let enabled = SCENE_FLAGS.read() & WAVE_ENABLED_BIT != 0;
    cpu.z.set(!enabled);
    if !enabled {
        cpu.charge(112 + 70 + 112);
        return cpu.rts();
    }
    let timer = PALETTE_WAVE_TIMER.read();
    let counted = timer.wrapping_sub(1);
    PALETTE_WAVE_TIMER.write(counted);
    cpu.flags_sub(timer, 1);
    if counted as i16 >= 0 {
        cpu.charge(112 + 56 + 112 + 70 + 112);
        return cpu.rts();
    }

    PALETTE_WAVE_TIMER.write(WAVE_TIMER_RELOAD);
    let previous = PALETTE_WAVE_STEP.read();
    let mut step = previous.wrapping_add(1);
    cpu.flags_add(previous, 1);
    cpu.flags_cmp(step, LAST_WAVE_STEP);
    cpu.charge(112 + 56 + 112 + 56 + 112 + 84 + 28 + 56);
    if (step as i16) <= LAST_WAVE_STEP as i16 {
        cpu.charge(70);
    } else {
        step = 0;
        cpu.flags_move(0u16);
        cpu.charge(56 + 56);
    }
    cpu.d[0].set_word(step);

    cpu.sync(0x05C63A)?;
    PALETTE_WAVE_STEP.write(step);
    cpu.charge(84 + 56);
    let mut row = step;
    if (step as i16) <= LAST_RISING_STEP {
        cpu.charge(70);
    } else {
        cpu.d[1].set_long(u32::from(LAST_WAVE_STEP));
        row = LAST_WAVE_STEP.wrapping_sub(step);
        cpu.d[1].set_word(row);
        cpu.charge(56 + 28 + 28 + 28);
    }
    let row_offset = row << WAVE_ROW_SHIFT;
    cpu.d[0].set_word(row_offset);
    cpu.x.set(row >> (16 - WAVE_ROW_SHIFT) & 1 != 0);
    cpu.a[1].set_long(PALETTE_LINE1_WAVE_TABLE.wrapping_add(sign_extended(row_offset)));
    // lea of an absolute short address sign-extends it, so a2 carries the high byte.
    cpu.a[2].set_long(short_address(PALETTE_BUFFER + PALETTE_LINE_BYTES));
    cpu.d[7].set_long(PALETTE_LINE_COLOURS - 1);
    cpu.flags_move(PALETTE_LINE_COLOURS - 1);
    cpu.charge(112 + 84 + 56 + 28);

    loop {
        cpu.sync(0x05C656)?;
        let colour = read_word(cpu.a[1].long());
        cpu.a[1].advance(2);
        write_word(cpu.a[2].long(), colour);
        cpu.a[2].advance(2);
        cpu.flags_move(colour);
        let count = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(count);
        if count == 0xFFFF {
            cpu.charge(84 + 98 + 112);
            return cpu.rts();
        }
        cpu.charge(84 + 70);
    }
}
