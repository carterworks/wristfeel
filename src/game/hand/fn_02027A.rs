use crate::prelude::*;

const STATE_ACTIVE_BIT: u8 = 0x80;

pub fn state_timer_object_tick(cpu: &Cpu) -> Next {
    cpu.sync(0x02027A)?;

    let object = cpu.a[0].long();
    let frames = state_timer_object::STATE_FRAMES.read(object);
    let next_frames = frames.wrapping_add(1);
    state_timer_object::STATE_FRAMES.write(object, next_frames);
    // X stays from the addq that counted the frame; each exit's test sets the rest.
    cpu.flags_add(frames, 1);

    let state = read_byte(object_slot::STATE.of(object));
    if state == 0 {
        cpu.flags_move(state);
        cpu.charge(112 + 84 + 70 + 112);
        return cpu.rts();
    }
    let held = read_byte(object_slot::SIGNAL_FLAGS.of(object));
    if held != 0 {
        cpu.flags_move(held);
        cpu.charge(112 + 84 + 56 + 84 + 70 + 112);
        return cpu.rts();
    }

    let resume_state = state_timer_object::RESUME_STATE.read(object);
    write_byte(object_slot::STATE.of(object), resume_state);
    write_byte(
        object_slot::STATE.of(object),
        resume_state & !STATE_ACTIVE_BIT,
    );
    let signal = object_slot::SIGNAL_FLAGS.read(object);
    cpu.flags_move(signal);
    if signal == 0 {
        cpu.charge(112 + 84 + 56 + 84 + 56 + 140 + 140 + 84 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(112 + 84 + 56 + 84 + 56 + 140 + 140 + 84 + 56 + 84);
    cpu.jump(OBJECT_DEFEAT, 0x02029C)
}
