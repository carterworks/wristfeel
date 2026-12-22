use crate::prelude::*;

const AWAITED_STATE: u8 = 0x0D;
const STATE_STEP: u8 = 4;

pub fn level_object_advance_on_current_state_0d(cpu: &Cpu) -> Next {
    cpu.sync(0x04D988)?;

    let current = sign_extended(CURRENT_OBJECT.read());
    let current_state = level_object::STATE.read(current);
    cpu.a[1].set_long(current);
    cpu.d[0].set_byte(current_state);

    if current_state != AWAITED_STATE {
        cpu.flags_cmp(current_state, AWAITED_STATE);
        cpu.charge(70 + 84 + 84 + 56 + 70 + 112);
        return cpu.rts();
    }

    let state = level_object::STATE.read(cpu.a[0].long());
    let advanced = state.wrapping_add(STATE_STEP);
    level_object::STATE.write(cpu.a[0].long(), advanced);
    cpu.flags_add(state, STATE_STEP);

    cpu.charge(70 + 84 + 84 + 56 + 56 + 112 + 112);
    cpu.rts()
}
