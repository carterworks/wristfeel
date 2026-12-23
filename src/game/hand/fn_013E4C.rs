use crate::prelude::*;

const PALETTE_STEP_REQUEST: u8 = 0x01;
const BACKDROP_FADE_FRAMES: u16 = 5;
const BACKDROP_FADE_STEP: u16 = 2;
const LINE0_CYCLE_FRAME_MASK: u16 = 0x3;
const LINE1_CYCLE_FRAME_MASK: u16 = 0x7;
const LAST_CYCLE_STEP: i16 = 2;
const LINE0_ENTRY_SHIFT: u8 = 3;
const LINE1_ENTRY_SHIFT: u8 = 4;

fn fade_backdrop(cpu: &Cpu) {
    let timer = SCENE_20_BACKDROP_FADE_TIMER.read();
    let counted = timer.wrapping_sub(1);
    SCENE_20_BACKDROP_FADE_TIMER.write(counted);
    // subq sets X like C
    cpu.x.set(timer == 0);
    cpu.charge(140);
    if counted as i16 >= 0 {
        cpu.charge(70);
    } else {
        SCENE_20_BACKDROP_FADE_TIMER.write(BACKDROP_FADE_FRAMES);
        let colour = SCENE_20_BACKDROP_COLOUR.read();
        let mut faded = colour.wrapping_sub(BACKDROP_FADE_STEP);
        // subq sets X like C
        cpu.x.set(colour < BACKDROP_FADE_STEP);
        cpu.charge(84 + 140 + 112 + 28);
        if faded as i16 >= 0 {
            cpu.charge(70);
        } else {
            faded = 0;
            cpu.charge(56 + 56);
        }
        cpu.d[0].set_word(faded);
        SCENE_20_BACKDROP_COLOUR.write(faded);
        write_word(PALETTE_BUFFER, faded);
        cpu.charge(112 + 84);
    }
}

fn cycle_line0(cpu: &Cpu) {
    let line0 = PALETTE_BUFFER;
    // lea ($EF00).w sign-extends the short address
    cpu.a[0].set_long(short_address(line0));
    let mut next = SCENE_20_LINE0_CYCLE_STEP.read().wrapping_add(1);
    cpu.charge(56 + 112 + 28 + 56);
    if (next as i16) <= LAST_CYCLE_STEP {
        cpu.d[0].set_word(next);
        cpu.charge(70);
    } else {
        next = 0;
        cpu.d[0].set_long(0);
        cpu.charge(56 + 28);
    }
    SCENE_20_LINE0_CYCLE_STEP.write(next);
    let offset = next << LINE0_ENTRY_SHIFT;
    cpu.d[0].set_word(offset);
    // asl sets X to the last bit shifted out
    cpu.x.set(next >> (16 - LINE0_ENTRY_SHIFT) & 1 != 0);
    let entry = SCENE_20_LINE0_CYCLE_TABLE.wrapping_add(sign_extended(offset));
    write_long(
        palette_line_layout::COLOUR13.of(line0),
        line0_cycle_entry::COLOURS_13_14.read(entry),
    );
    let colour15 = line0_cycle_entry::COLOUR15.read(entry);
    palette_line_layout::COLOUR15.write(line0, colour15);
    cpu.flags_move(colour15);
    cpu.charge(112 + 84 + 210 + 154);
}

fn show_line1_step(cpu: &Cpu) {
    let next = cpu.d[0].word();
    let line1 = PALETTE_BUFFER + PALETTE_LINE_LAYOUT_SIZE;
    SCENE_20_LINE1_CYCLE_STEP.write(next);
    let offset = next << LINE1_ENTRY_SHIFT;
    cpu.d[0].set_word(offset);
    // asl sets X to the last bit shifted out
    cpu.x.set(next >> (16 - LINE1_ENTRY_SHIFT) & 1 != 0);
    let entry = SCENE_20_LINE1_CYCLE_TABLE.wrapping_add(sign_extended(offset));
    write_long(
        palette_line_layout::COLOUR9.of(line1),
        line1_cycle_entry::COLOURS_9_10.read(entry),
    );
    palette_line_layout::COLOUR11.write(line1, line1_cycle_entry::COLOUR11.read(entry));
    write_long(
        palette_line_layout::COLOUR13.of(line1),
        line1_cycle_entry::COLOURS_13_14.read(entry),
    );
    let colour15 = line1_cycle_entry::COLOUR15.read(entry);
    palette_line_layout::COLOUR15.write(line1, colour15);
    cpu.flags_move(colour15);
    cpu.charge(112 + 98 + 210 + 154 + 210 + 154 + 112);
}

pub fn scene_20_palette_step(cpu: &Cpu) -> Next {
    cpu.sync(0x013E4C)?;
    let flags = SCENE_FLAGS.read();
    SCENE_FLAGS.write(flags & !PALETTE_STEP_REQUEST);
    cpu.z.set(flags & PALETTE_STEP_REQUEST == 0);
    if flags & PALETTE_STEP_REQUEST == 0 {
        cpu.charge(140 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(140 + 84);
    cpu.sync(0x013E56)?;

    fade_backdrop(cpu);
    let line0_phase = FRAME_COUNTER.read() & LINE0_CYCLE_FRAME_MASK;
    cpu.d[1].set_word(line0_phase);
    cpu.flags_move(line0_phase);
    cpu.charge(84 + 56);
    if line0_phase != 0 {
        cpu.charge(70);
    } else {
        cpu.charge(56);
        cpu.sync(0x013E8A)?;

        cycle_line0(cpu);
    }
    cpu.sync(0x013EB2)?;

    let line1_phase = FRAME_COUNTER.read() & LINE1_CYCLE_FRAME_MASK;
    cpu.d[1].set_word(line1_phase);
    if line1_phase != 0 {
        cpu.flags_move(line1_phase);
        cpu.charge(84 + 56 + 70 + 112);
        return cpu.rts();
    }
    let line1 = PALETTE_BUFFER + PALETTE_LINE_LAYOUT_SIZE;
    // lea ($EF20).w sign-extends the short address
    cpu.a[0].set_long(short_address(line1));
    let step = SCENE_20_LINE1_CYCLE_STEP.read();
    let raised = step.wrapping_add(1);
    // addq sets X like C
    cpu.x.set(step == 0xFFFF);
    cpu.charge(84 + 56 + 56 + 56 + 112 + 28 + 56);
    if (raised as i16) <= LAST_CYCLE_STEP {
        cpu.d[0].set_word(raised);
        cpu.flags_cmp(raised, LAST_CYCLE_STEP as u16);
        cpu.charge(70);
    } else {
        cpu.d[0].set_long(0);
        cpu.flags_move(0u32);
        cpu.charge(56 + 28);
    }
    cpu.sync(0x013ED0)?;

    show_line1_step(cpu);
    cpu.rts()
}
