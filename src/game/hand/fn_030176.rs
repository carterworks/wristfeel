use crate::prelude::*;

const AWAITED_CUE: u8 = 6;
const CUE_STATE: u8 = 4;

pub fn cue_follower_state_on_cue_6(cpu: &Cpu) -> Next {
    cpu.sync(0x030176)?;

    let cue_pattern = short_address(ROUTINE_460_CUE_PATTERN.address);
    cpu.a[1].set_long(cue_pattern);
    let cue = routine_460_cue_pattern_layout::CUE_VALUE.read(cue_pattern);
    cpu.d[0].set_byte(cue);
    cpu.flags_cmp(cue, AWAITED_CUE);
    if cue != AWAITED_CUE {
        cpu.charge(70 + 56 + 84 + 56 + 70 + 112);
        return cpu.rts();
    }
    level_object::STATE.write(cpu.a[0].long(), CUE_STATE);
    cpu.flags_move(CUE_STATE);
    cpu.charge(70 + 56 + 84 + 56 + 56 + 112 + 112);
    cpu.rts()
}
