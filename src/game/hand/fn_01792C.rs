use crate::prelude::*;

const ENTERED_STATE: u8 = 9;

pub fn level_object_enter_state_9(cpu: &Cpu) -> Next {
    cpu.sync(0x01792C)?;

    let object = cpu.a[0].long();
    level_object::STATE.write(object, ENTERED_STATE);
    level_object::SUBSTATE.write(object, 0);
    cpu.flags_move(0u8);

    cpu.charge(70 + 112 + 112 + 112);
    cpu.rts()
}
