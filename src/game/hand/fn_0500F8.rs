use crate::prelude::*;

const NEXT_STATE_STEP: u8 = 4;

pub fn release_wait_object_wait_flag(cpu: &Cpu) -> Next {
    cpu.sync(0x0500F8)?;

    let released = RELEASE_WAIT_FLAG.read();
    if released == 0 {
        cpu.flags_move(released);
        cpu.charge(70 + 84 + 70 + 112);
    } else {
        let object = cpu.a[0].long();
        let state = read_byte(object_slot::STATE.of(object));
        let next_state = state.wrapping_add(NEXT_STATE_STEP);
        write_byte(object_slot::STATE.of(object), next_state);
        cpu.flags_add(state, NEXT_STATE_STEP);
        cpu.charge(70 + 84 + 56 + 112 + 112);
    }
    cpu.rts()
}
