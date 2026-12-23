use crate::prelude::*;

const VARIANT_LEVEL_FLAGS: u16 = 0x11;
const CLEARED_LONGS: u8 = 3;
const LEADING_PRESETS: i32 = 4;
const LEADING_PRESET: u32 = 0x000F_0000;
const PRESETS_BEFORE_SYNC: i32 = 7;
const LAST_PRESET_STEP: i32 = 7;

fn preset_value(index: i32) -> u32 {
    if index < LEADING_PRESETS {
        return LEADING_PRESET;
    }
    (index as u32).wrapping_sub(LEADING_PRESETS as u32) << 16
}

fn preset_step(index: i32) -> i32 {
    index - LEADING_PRESETS
}

fn store_presets(cpu: &Cpu, first: i32, end: i32) {
    let mut stored: i64 = 0;
    for index in first..end {
        write_long(cpu.a[1].long(), preset_value(index));
        cpu.a[1].advance(4);
        stored += 1;
    }
    cpu.flags_move(preset_value(end - 1));
    cpu.charge(stored * 140);
}

fn presets_end() -> i32 {
    let mut index = PRESETS_BEFORE_SYNC;
    while preset_step(index) <= LAST_PRESET_STEP {
        index += 1;
    }
    index
}

pub fn level_spawn_state_reset(cpu: &Cpu) -> Next {
    cpu.sync(0x009AFE)?;

    let mut cleared_long = LEVEL_SPAWN_CLEARED_LONGS;
    for _ in 0..CLEARED_LONGS {
        write_long(cleared_long, 0);
        cleared_long = cleared_long.wrapping_add(4);
    }
    cpu.flags_move(0u32);
    LEVEL_FLAGS.write(0);
    LEVEL_SCRIPT_TIMER.write(0);
    let variant = LEVEL_INIT_VARIANT.read();
    cpu.flags_move(variant);
    cpu.charge(168 + 168 + 168 + 112 + 112 + 84);
    if variant != 0 {
        LEVEL_FLAGS.write(VARIANT_LEVEL_FLAGS);
        cpu.flags_move(VARIANT_LEVEL_FLAGS);
        cpu.charge(56 + 112);
    } else {
        cpu.charge(70);
    }

    cpu.sync(0x009B2E)?;
    // lea of an absolute short address sign-extends it, so a1 carries the high byte.
    cpu.a[1].set_long(short_address(LEVEL_SPAWN_PRESET_LONGS));
    cpu.charge(56);
    store_presets(cpu, 0, PRESETS_BEFORE_SYNC);

    cpu.sync(0x009B5C)?;
    store_presets(cpu, PRESETS_BEFORE_SYNC, presets_end());
    write_word(PALETTE_CYCLE_MODE.address, 0);
    cpu.flags_move(0u16);
    cpu.charge(112 + 112);
    cpu.rts()
}
