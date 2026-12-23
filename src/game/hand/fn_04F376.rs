use crate::prelude::*;

const NEXT_STEP: u8 = 4;
const PHASE_FRAME_MASK: u16 = 7;
const PHASE_COUNT_MASK: u16 = 7;

pub fn frame_step_controller_step_8(cpu: &Cpu) -> Next {
    cpu.sync(0x04F376)?;

    let palette_step = effect_step_bytes_layout::PALETTE_STEP.read(EFFECT_STEP_BYTES.address);
    cpu.d[0].set_byte(palette_step);
    cpu.charge(70 + 84 + 84);
    if palette_step == effect_step_bytes_layout::PENDING.read(EFFECT_STEP_BYTES.address) {
        cpu.charge(70);
    } else {
        FRAME_STEP_CONTROLLER_STEP.write(FRAME_STEP_CONTROLLER_STEP.read().wrapping_add(NEXT_STEP));
        effect_step_bytes_layout::PENDING.write(EFFECT_STEP_BYTES.address, palette_step);
        let countdown_before = FRAME_STEP_CONTROLLER_COUNTDOWN.read();
        let countdown = countdown_before.wrapping_sub(1);
        FRAME_STEP_CONTROLLER_COUNTDOWN.write(countdown);
        cpu.d[0].set_word(countdown);
        let step_bytes_word = read_word(EFFECT_STEP_BYTES.address);
        cpu.flags_sub(countdown_before, 1);
        cpu.flags_cmp(countdown, step_bytes_word);
        cpu.charge(56 + 112 + 140 + 112 + 84 + 84);

        cpu.sync(0x04F402)?;

        if countdown == step_bytes_word {
            cpu.charge(70);
        } else {
            let new_step = countdown as u8;
            effect_step_bytes_layout::PALETTE_STEP.write(EFFECT_STEP_BYTES.address, new_step);
            effect_step_bytes_layout::PENDING.write(EFFECT_STEP_BYTES.address, new_step);
            cpu.a[1].set_long(sign_extended(FRAME_STEP_CONTROLLER_OBJECT.read()));
            write_byte(object_slot::SIGNAL_FLAGS.of(cpu.a[1].long()), new_step);
            cpu.charge(56 + 84 + 84 + 56 + 56 + 84);
        }
    }

    let frame_phase = FRAME_COUNTER.read() & PHASE_FRAME_MASK;
    cpu.d[0].set_word(frame_phase);
    cpu.charge(84 + 56);
    if frame_phase != 0 {
        cpu.flags_move(frame_phase);
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    let phase_before = FRAME_STEP_CONTROLLER_PHASE.read();
    let mut phase = phase_before.wrapping_add(1);
    cpu.flags_add(phase_before, 1);
    phase &= PHASE_COUNT_MASK;
    FRAME_STEP_CONTROLLER_PHASE.write(phase);
    cpu.flags_move(phase);
    cpu.charge(56 + 112 + 140 + 112);
    cpu.rts()
}
