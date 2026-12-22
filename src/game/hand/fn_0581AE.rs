use crate::prelude::*;

const NEXT_STATE_STEP: u8 = 4;
const DISMISSED: u8 = 0xFF;
const TWO_LINES_WORDS: u32 = 32;
const ONE_LINE_WORDS: u32 = 16;
const FADE_STEPS: u16 = 0x0F;

fn copy_colour(cpu: &Cpu) {
    let colour = read_word(cpu.a[1].long());
    write_word(cpu.a[2].long(), colour);
    cpu.a[2].advance(2);
    cpu.a[1].advance(2);
    cpu.flags_move(colour);
}

fn count_down(cpu: &Cpu) -> bool {
    let remaining = cpu.d[7].word().wrapping_sub(1);
    cpu.d[7].set_word(remaining);
    if remaining == 0xFFFF {
        cpu.charge(98);
        return false;
    }
    cpu.charge(70);
    true
}

pub fn level_scene_object_load_palette(cpu: &Cpu) -> Next {
    cpu.sync(0x0581AE)?;

    let object = cpu.a[0].long();
    let state = level_object::STATE.read(object);
    level_object::STATE.write(object, state.wrapping_add(NEXT_STATE_STEP));
    cpu.flags_add(state, NEXT_STATE_STEP);
    LEVEL_SCENE_DISMISS_FLAG.write(DISMISSED);

    cpu.a[1].set_long(LEVEL_SCENE_PALETTE);
    cpu.a[2].set_long(short_address(PALETTE_SAVED_COPY));
    cpu.a[3].set_long(LEVEL_SCENE_SAVED_PALETTE);
    cpu.d[7].set_long(TWO_LINES_WORDS - 1);
    cpu.flags_move(TWO_LINES_WORDS - 1);
    cpu.charge(70 + 112 + 112 + 84 + 56 + 84 + 28);

    loop {
        cpu.sync(0x0581D6)?;
        let current_colour = cpu.a[2].long() - (PALETTE_SAVED_COPY - PALETTE_BUFFER);
        write_word(cpu.a[3].long(), read_word(current_colour));
        cpu.a[3].advance(2);
        copy_colour(cpu);
        cpu.charge(112 + 84);
        if !count_down(cpu) {
            break;
        }
    }

    cpu.a[1].set_long(short_address(PALETTE_BUFFER + PALETTE_LINE_LAYOUT_SIZE));
    cpu.d[7].set_long(ONE_LINE_WORDS - 1);
    cpu.flags_move(ONE_LINE_WORDS - 1);
    cpu.charge(56 + 28);

    loop {
        cpu.sync(0x0581E6)?;
        copy_colour(cpu);
        cpu.charge(84);
        if !count_down(cpu) {
            break;
        }
    }

    let object = cpu.a[0].long();
    level_scene_object::STEPS_LEFT.write(object, FADE_STEPS);
    level_scene_object::TIMER.write(object, 0);
    cpu.flags_move(0u16);
    cpu.charge(112 + 112 + 112);
    cpu.rts()
}
