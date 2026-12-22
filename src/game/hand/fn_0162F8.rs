use crate::prelude::*;

const ENTERED_STATE: u8 = 4;
const PENDING_ACTION: u8 = 1;

pub fn level_object_enter_state_4_with_pending_action(cpu: &Cpu) -> Next {
    cpu.sync(0x0162F8)?;

    level_object::STATE.write(cpu.a[0].long(), ENTERED_STATE);
    OBJECT_PENDING_ACTION.write(PENDING_ACTION);
    cpu.flags_move(PENDING_ACTION);

    cpu.charge(70 + 112 + 140 + 112);
    cpu.rts()
}
