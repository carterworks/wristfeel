use crate::prelude::*;

const FIRST_SIDE_STATE: u8 = 1;
const SECOND_SIDE_STATE: u8 = 2;

pub fn routine_5b8_pick_state_after_delay(cpu: &Cpu) -> Next {
    cpu.sync(0x02AD20)?;

    let object = cpu.a[0].long();
    let delay = object_slot::DELAY_FRAMES.read(object);
    let remaining = delay.wrapping_sub(1);
    object_slot::DELAY_FRAMES.write(object, remaining);
    if remaining != 0 {
        cpu.flags_sub(delay, 1);
        cpu.charge(70 + 112 + 70 + 112);
        return cpu.rts();
    }

    write_byte(object_slot::STATE.of(object), FIRST_SIDE_STATE);
    let side_choice = ROUTINE_5B8_SIDE_CHOICE.read();
    if side_choice == 0 {
        cpu.flags_move(side_choice);
        cpu.charge(70 + 112 + 56 + 112 + 84 + 70 + 112);
    } else {
        write_byte(object_slot::STATE.of(object), SECOND_SIDE_STATE);
        cpu.flags_move(SECOND_SIDE_STATE);
        cpu.charge(70 + 112 + 56 + 112 + 84 + 56 + 112 + 112);
    }
    // X survives from the delay subq, which reached zero without a borrow.
    cpu.x.set(false);
    cpu.rts()
}
