use crate::prelude::*;

const STARTED_BIT: u8 = 0x80;
const WAITING_FRAME: u8 = 0x15;
const RELEASE_PHASE: u16 = 2;
const RELEASED_STATE: u8 = 4;
const TIMEOUT_FRAMES: u16 = 0x60;
const TIMED_OUT_STATE: u8 = 1;

pub fn routine_40c_wait_for_phase_or_timeout(cpu: &Cpu) -> Next {
    cpu.sync(0x021B8E)?;

    let object = cpu.a[0].long();
    let state = read_byte(object_slot::STATE.of(object));
    write_byte(object_slot::STATE.of(object), state | STARTED_BIT);
    cpu.z.set(state & STARTED_BIT == 0);
    cpu.charge(70 + 140);
    if state & STARTED_BIT != 0 {
        cpu.charge(70);
    } else {
        object_slot::FRAME.write(object, WAITING_FRAME);
        routine_40c_object::STATE_FRAMES.write(object, 0);
        cpu.charge(56 + 112 + 112);
    }

    let phase = ROUTINE_40C_PHASE.read();
    cpu.charge(112);
    if phase == RELEASE_PHASE {
        write_byte(object_slot::STATE.of(object), RELEASED_STATE);
        cpu.flags_move(RELEASED_STATE);
        cpu.charge(56 + 112 + 70 + 112);
        return cpu.rts();
    }

    let frames = routine_40c_object::STATE_FRAMES.read(object);
    cpu.charge(70 + 112);
    if (frames as i16) < TIMEOUT_FRAMES as i16 {
        cpu.flags_cmp(frames, TIMEOUT_FRAMES);
        cpu.charge(70 + 112);
        return cpu.rts();
    }

    write_byte(object_slot::STATE.of(object), TIMED_OUT_STATE);
    cpu.flags_move(TIMED_OUT_STATE);
    cpu.charge(56 + 112 + 112);
    cpu.rts()
}
