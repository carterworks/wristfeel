use crate::prelude::*;

const RESTART_STATE: u8 = 4;
const RESTART_COUNTDOWN: u16 = 0x2B;

pub fn routine_640_wait_restart(cpu: &Cpu) -> Next {
    cpu.sync(0x042C1E)?;

    let object = cpu.a[0].long();
    let countdown = routine_640_object::COUNTDOWN.read(object);
    let remaining = countdown.wrapping_sub(1);
    routine_640_object::COUNTDOWN.write(object, remaining);
    cpu.flags_sub(countdown, 1);
    if remaining & 0x8000 == 0 {
        cpu.charge(70 + 112 + 70 + 84);
        return cpu.jump(OBJECT_DRAW_LIST_ADD, 0x042C92);
    }

    write_byte(object_slot::STATE.of(object), RESTART_STATE);
    routine_640_object::COUNTDOWN.write(object, RESTART_COUNTDOWN);
    object_slot::FRAME_INDEX.write(object, 0);
    // X stays from the subq that ran the countdown out.
    cpu.flags_move(0u8);
    cpu.charge(70 + 112 + 56 + 112 + 112 + 112 + 84);
    cpu.jump(OBJECT_DRAW_LIST_ADD, 0x042C92)
}
