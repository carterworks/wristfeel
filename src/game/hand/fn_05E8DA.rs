use crate::prelude::*;

const PAD_TUNE_SCENE: u8 = 0x11;
const DRIFT_FRAME_MASK: u16 = 0x3;
const PAD_UP: u8 = 0;
const PAD_DOWN: u8 = 1;
const PAD_LEFT: u8 = 2;
const PAD_RIGHT: u8 = 3;
const PAD_C: u8 = 5;
const PAD_A: u8 = 6;
const TUNE_STEP: u16 = 4;

fn raise_byte(cpu: &Cpu, address: u32) {
    let old = read_byte(address);
    write_byte(address, old.wrapping_add(1));
    cpu.flags_add(old, 1);
}

fn lower_byte(cpu: &Cpu, address: u32) {
    let old = read_byte(address);
    write_byte(address, old.wrapping_sub(1));
    cpu.flags_sub(old, 1);
}

fn raise_word(cpu: &Cpu, address: u32) {
    let old = read_word(address);
    write_word(address, old.wrapping_add(TUNE_STEP));
    cpu.flags_add(old, TUNE_STEP);
}

fn lower_word(cpu: &Cpu, address: u32) {
    let old = read_word(address);
    write_word(address, old.wrapping_sub(TUNE_STEP));
    cpu.flags_sub(old, TUNE_STEP);
}

fn pad_bit(pad: u32, button: u8) -> bool {
    read_byte(pad) >> button & 1 != 0
}

/// Charges for the step that follows when the button is held.
fn is_held(cpu: &Cpu, pad: u32, button: u8) -> bool {
    if pad_bit(pad, button) {
        cpu.charge(112 + 56 + 112);
        return true;
    }
    // btst sets only Z, so N, V and C stay from the last addq or subq that ran.
    cpu.z.set(true);
    cpu.charge(112 + 70);
    false
}

pub fn offset_source_drift_or_pad_tune(cpu: &Cpu) -> Next {
    cpu.sync(0x05E8DA)?;
    let object = cpu.a[0].long();
    let scene = SCENE_ID.read();
    if scene != PAD_TUNE_SCENE {
        let phase = FRAME_COUNTER.read() & DRIFT_FRAME_MASK;
        cpu.d[0].set_word(phase);
        cpu.charge(112 + 84 + 84 + 56);
        if phase != 0 {
            cpu.flags_move(phase);
            cpu.charge(70);
        } else {
            raise_byte(cpu, offset_source_object::OFFSET_X.of(object));
            cpu.charge(56 + 112);
        }
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.flags_cmp(scene, PAD_TUNE_SCENE);
    cpu.charge(112 + 70);
    if is_held(cpu, PAD2_STATE.address, PAD_RIGHT) {
        lower_word(cpu, offset_source_object::PAD_TUNED_X.of(object));
    }
    cpu.sync(0x05E902)?;

    if pad_bit(PAD2_STATE.address, PAD_LEFT) {
        cpu.z.set(false);
        cpu.charge(112 + 56);
        cpu.sync(0x05E90A)?;
        let object = cpu.a[0].long();
        raise_word(cpu, offset_source_object::PAD_TUNED_X.of(object));
        cpu.charge(112);
    } else {
        cpu.z.set(true);
        cpu.charge(112 + 70);
    }
    let object = cpu.a[0].long();
    if is_held(cpu, PAD2_STATE.address, PAD_UP) {
        raise_word(cpu, offset_source_object::PAD_TUNED_Y.of(object));
    }
    if is_held(cpu, PAD2_STATE.address, PAD_DOWN) {
        lower_word(cpu, offset_source_object::PAD_TUNED_Y.of(object));
    }
    if is_held(cpu, PAD1_STATE.address, PAD_A) {
        raise_word(cpu, offset_source_object::PAD_TUNED_Z.of(object));
    }
    cpu.sync(0x05E932)?;

    let object = cpu.a[0].long();
    if is_held(cpu, PAD1_STATE.address, PAD_C) {
        lower_word(cpu, offset_source_object::PAD_TUNED_Z.of(object));
    }
    if is_held(cpu, PAD1_STATE.address, PAD_RIGHT) {
        raise_byte(cpu, offset_source_object::OFFSET_X.of(object));
    }
    cpu.sync(0x05E94A)?;

    let object = cpu.a[0].long();
    if is_held(cpu, PAD1_STATE.address, PAD_LEFT) {
        lower_byte(cpu, offset_source_object::OFFSET_X.of(object));
    }
    if is_held(cpu, PAD1_STATE.address, PAD_UP) {
        raise_byte(cpu, offset_source_object::OFFSET_Y.of(object));
    }
    if is_held(cpu, PAD1_STATE.address, PAD_DOWN) {
        lower_byte(cpu, offset_source_object::OFFSET_Y.of(object));
    }
    cpu.charge(112);
    cpu.rts()
}
