use crate::prelude::*;

const REQUIRED_SCRIPT_STEP: u8 = 2;
const ENTERED_STATE: u8 = 1;

pub fn level_object_enter_state_1_after_script_step_2(cpu: &Cpu) -> Next {
    cpu.sync(0x02AAAA)?;

    let script_step = LEVEL_SCRIPT_STEP.read();
    if (script_step as i8) < REQUIRED_SCRIPT_STEP as i8 {
        cpu.flags_cmp(script_step, REQUIRED_SCRIPT_STEP);
        cpu.charge(70 + 112 + 70 + 112);
    } else {
        level_object::STATE.write(cpu.a[0].long(), ENTERED_STATE);
        cpu.flags_move(ENTERED_STATE);
        cpu.charge(70 + 112 + 56 + 112 + 112);
    }
    cpu.rts()
}
