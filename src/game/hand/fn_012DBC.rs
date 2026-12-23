use crate::prelude::*;

const QUAKE_MIN_X: u16 = 0x40;
const QUAKE_MAX_X: u16 = 0x80;
const SHAKE_BIT: u8 = 0x08;
const SHAKE_WORD: u16 = 0x1E;
const QUAKE_SOUND_MODE: u8 = 2;
const QUAKE_TEMPO: u8 = 0x1D;
const QUIET_SOUND_MODE: u8 = 0;
const QUIET_TEMPO: u8 = 0x0A;
const RANDOM_STEP_MASK: u16 = 0x01FF;
const RANDOM_STEP_BIAS: u16 = 0x00C0;
const STRENGTH_LIMIT: u16 = 0x4000;
const STRENGTH_DECAY: u16 = 0x0100;

pub fn quake_scene_step(cpu: &Cpu) -> Next {
    cpu.sync(0x012DBC)?;

    write_word(CAMERA_MIN_X.address, QUAKE_MIN_X);
    write_word(CAMERA_MAX_X.address, QUAKE_MAX_X);
    let active = QUAKE_ACTIVE.read();
    cpu.flags_move(active);
    // lea of an absolute short address sign-extends it, so a1 carries the high byte.
    let strength_base = short_address(HUD_TILE_COORD.address);
    if active == 0 {
        cpu.charge(70 + 112 + 112 + 84 + 56);

        cpu.sync(0x012E48)?;
        sound_state_layout::MODE.write(SOUND_STATE, QUIET_SOUND_MODE);
        sound_state_layout::TEMPO.write(SOUND_STATE, QUIET_TEMPO);
        cpu.a[1].set_long(strength_base);
        let strength = QUAKE_STRENGTH.read();
        let mut lowered = strength.wrapping_sub(STRENGTH_DECAY);
        cpu.flags_sub(strength, STRENGTH_DECAY);
        cpu.charge(140 + 140 + 70 + 56 + 84 + 56);
        if (lowered as i16) < 0 {
            cpu.d[0].set_long(0);
            lowered = 0;
            cpu.charge(56 + 28);
        } else {
            cpu.d[0].set_word(lowered);
            cpu.charge(70);
        }
        QUAKE_STRENGTH.write(lowered);
        cpu.flags_move(lowered);
        cpu.charge(84 + 112);
        return cpu.rts();
    }
    cpu.charge(70 + 112 + 112 + 84 + 70);

    cpu.sync(0x012E5A)?;
    let scene = SCENE_FLAGS.read();
    SCENE_FLAGS.write(scene | SHAKE_BIT);
    CAMERA_Y_EFFECT_WORD.write(SHAKE_WORD);
    sound_state_layout::MODE.write(SOUND_STATE, QUAKE_SOUND_MODE);
    sound_state_layout::TEMPO.write(SOUND_STATE, QUAKE_TEMPO);
    cpu.a[1].set_long(strength_base);
    let strength = QUAKE_STRENGTH.read();
    let random = read_word(random_value_layout::LOW_WORD_HIGH_BYTE.of(RANDOM_VALUE.address));
    let masked = random & RANDOM_STEP_MASK;
    let step = masked.wrapping_sub(RANDOM_STEP_BIAS);
    cpu.d[1].set_word(step);
    let mut raised = strength.wrapping_add(step);
    cpu.flags_add(strength, step);
    cpu.charge(140 + 112 + 140 + 140 + 56 + 84 + 84 + 56 + 56 + 28);
    if (raised as i16) < 0 {
        cpu.d[0].set_long(0);
        raised = 0;
        cpu.flags_move(0u32);
        cpu.charge(56 + 28);
    } else {
        cpu.d[0].set_word(raised);
        cpu.charge(70);
    }

    cpu.sync(0x012E90)?;
    cpu.flags_cmp(raised, STRENGTH_LIMIT);
    if raised as i16 > STRENGTH_LIMIT as i16 {
        cpu.charge(56 + 70 + 112);
        return cpu.rts();
    }
    QUAKE_STRENGTH.write(raised);
    cpu.flags_move(raised);
    cpu.charge(56 + 56 + 84 + 112);
    cpu.rts()
}
