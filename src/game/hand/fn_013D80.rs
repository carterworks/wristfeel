use crate::prelude::*;

const ANIMATE_PALETTE: u8 = 0x01;
const EVERY_8_FRAMES: u16 = 0x07;
const EVERY_4_FRAMES: u16 = 0x03;
const EVERY_2_FRAMES: u16 = 0x01;
const LINE1_COLOUR13_LAST_STEP: u16 = 14;
const TWO_STEP_LAST_STEP: i16 = 1;
const CORNER_FLAG: u8 = 0x10;
const CORNER_LEFT_X: u16 = 0x110;
const CORNER_BOTTOM_Y: u16 = 0xE0;

fn word_entry(table: u32, step: u16) -> u32 {
    table.wrapping_add(sign_extended(step.wrapping_mul(2)))
}

/// Returns the step after `step` of a cycle of two colours.
fn other_step(cpu: &Cpu, step: u16) -> u16 {
    let next = step.wrapping_add(1);
    cpu.charge(56 + 56 + 84 + 28 + 56 + 84 + 28 + 154);
    if next as i16 > TWO_STEP_LAST_STEP {
        cpu.d[0].set_long(0);
        cpu.charge(56 + 28);
        return 0;
    }
    cpu.charge(70);
    next
}

fn read_colour(cpu: &Cpu, table: u32, step: u16) -> u16 {
    cpu.d[0].set_word(step.wrapping_mul(2));
    cpu.x.set(step >> 15 != 0);
    let colour = read_word(word_entry(table, step));
    cpu.flags_move(colour);
    colour
}

/// Marks a player who is in the lower right corner of the level.
fn update_corner_flag(cpu: &Cpu) {
    cpu.a[1].set_long(short_address(PLAYER_OBJECT));
    let x = player_object_layout::X.read(PLAYER_OBJECT);
    let y = player_object_layout::Y.read(PLAYER_OBJECT);
    cpu.d[1].set_word(x);
    cpu.d[2].set_word(y);
    let player_flags = object_slot::FLAGS.read(PLAYER_OBJECT);
    cpu.z.set(player_flags & CORNER_FLAG == 0);
    object_slot::FLAGS.write(PLAYER_OBJECT, player_flags & !CORNER_FLAG);
    cpu.flags_cmp(x, CORNER_LEFT_X);
    cpu.charge(56 + 84 + 84 + 140 + 56);
    if (x as i16) < CORNER_LEFT_X as i16 {
        cpu.charge(70 + 112);
        return;
    }
    cpu.flags_cmp(y, CORNER_BOTTOM_Y);
    cpu.charge(56 + 56);
    if y as i16 > CORNER_BOTTOM_Y as i16 {
        cpu.charge(70 + 112);
        return;
    }
    let cleared = object_slot::FLAGS.read(PLAYER_OBJECT);
    cpu.z.set(cleared & CORNER_FLAG == 0);
    object_slot::FLAGS.write(PLAYER_OBJECT, cleared | CORNER_FLAG);
    cpu.charge(56 + 140 + 112);
}

pub fn scene_18_frame_update(cpu: &Cpu) -> Next {
    cpu.sync(0x013D80)?;
    let flags = SCENE_FLAGS.read();
    cpu.z.set(flags & ANIMATE_PALETTE == 0);
    SCENE_FLAGS.write(flags & !ANIMATE_PALETTE);
    cpu.charge(140);
    if flags & ANIMATE_PALETTE != 0 {
        cpu.charge(56);
        cpu.sync(0x013D88)?;
        let mut phase = FRAME_COUNTER.read() & EVERY_8_FRAMES;
        cpu.d[1].set_word(phase);
        cpu.flags_move(phase);
        cpu.charge(84 + 56);
        if phase == 0 {
            cpu.a[0].set_long(short_address(PALETTE_BUFFER + PALETTE_LINE_LAYOUT_SIZE));
            let step = SCENE_18_LINE1_COLOUR13_STEP.read();
            let mut next = step.wrapping_add(1);
            cpu.flags_add(step, 1);
            cpu.flags_cmp(next, LINE1_COLOUR13_LAST_STEP);
            cpu.charge(56 + 56 + 84 + 28 + 56);
            if (next as i16) <= LINE1_COLOUR13_LAST_STEP as i16 {
                cpu.charge(70);
            } else {
                next = 0;
                cpu.d[0].set_long(0);
                cpu.flags_move(0u32);
                cpu.charge(56 + 28);
            }
            cpu.d[0].set_word(next);
            cpu.sync(0x013DA4)?;
            let next = cpu.d[0].word();
            SCENE_18_LINE1_COLOUR13_STEP.write(next);
            let colour = read_colour(cpu, SCENE_18_LINE1_COLOUR13_TABLE, next);
            palette_line_layout::COLOUR13.write(cpu.a[0].long(), colour);
            phase = cpu.d[1].word();
            cpu.charge(84 + 28 + 154);
        } else {
            cpu.charge(70);
        }
        phase &= EVERY_4_FRAMES;
        cpu.d[1].set_word(phase);
        cpu.flags_move(phase);
        cpu.charge(56);
        if phase == 0 {
            cpu.a[0].set_long(short_address(PALETTE_BUFFER + PALETTE_LINE_LAYOUT_SIZE));
            let next = other_step(cpu, SCENE_18_LINE1_COLOUR15_STEP.read());
            SCENE_18_LINE1_COLOUR15_STEP.write(next);
            let colour = read_colour(cpu, SCENE_18_LINE1_COLOUR15_TABLE, next);
            palette_line_layout::COLOUR15.write(cpu.a[0].long(), colour);
        } else {
            cpu.charge(70);
        }
        cpu.sync(0x013DD4)?;
        let phase = cpu.d[1].word() & EVERY_2_FRAMES;
        cpu.d[1].set_word(phase);
        cpu.flags_move(phase);
        cpu.charge(56);
        if phase == 0 {
            cpu.a[0].set_long(short_address(PALETTE_BUFFER));
            let next = other_step(cpu, SCENE_18_LINE0_COLOUR13_STEP.read());
            SCENE_18_LINE0_COLOUR13_STEP.write(next);
            let colour = read_colour(cpu, SCENE_18_LINE0_COLOUR13_TABLE, next);
            palette_line_layout::COLOUR13.write(cpu.a[0].long(), colour);
        } else {
            cpu.charge(70);
        }
    } else {
        cpu.charge(70);
    }
    cpu.sync(0x013DF8)?;
    update_corner_flag(cpu);
    cpu.rts()
}
