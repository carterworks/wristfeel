use crate::prelude::*;

const PHASE_FRAME_MASK: u16 = 7;
const PHASE_COUNT_MASK: u16 = 7;

pub fn frame_step_controller_step_10(cpu: &Cpu) -> Next {
    cpu.sync(0x04F37E)?;

    cpu.charge(70 + 84);
    if read_byte(EFFECT_STEP_BYTES.address) == 0 {
        cpu.charge(70);
    } else {
        cpu.charge(56 + 84);
        if FRAME_STEP_CONTROLLER_OBJECT_FLAG.read() == 0 {
            cpu.charge(70);
        } else {
            FRAME_STEP_CONTROLLER_STEP.write(0);
            cpu.charge(56 + 112);
        }
    }

    let phase_frame = FRAME_COUNTER.read() & PHASE_FRAME_MASK;
    cpu.d[0].set_word(phase_frame);
    cpu.charge(84 + 56);
    if phase_frame != 0 {
        cpu.flags_move(phase_frame);
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    let phase = FRAME_STEP_CONTROLLER_PHASE.read();
    cpu.x.set(phase == 0xFFFF);
    let next_phase = phase.wrapping_add(1) & PHASE_COUNT_MASK;
    FRAME_STEP_CONTROLLER_PHASE.write(next_phase);
    cpu.flags_move(next_phase);
    cpu.charge(56 + 112 + 140 + 112);
    cpu.rts()
}
