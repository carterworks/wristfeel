use crate::prelude::*;

const ENTERED_STATE: u8 = 8;

pub fn level_object_enter_state_8_on_player_mode(cpu: &Cpu) -> Next {
    cpu.sync(0x045212)?;

    // One word read covers player_control_mode and player_action_phase.
    let player_mode = read_word(PLAYER_CONTROL_MODE.address);
    cpu.d[0].set_word(player_mode);
    if player_mode == 0 {
        cpu.flags_move(player_mode);
        cpu.charge(70 + 84 + 70 + 112);
    } else {
        level_object::STATE.write(cpu.a[0].long(), ENTERED_STATE);
        cpu.flags_move(ENTERED_STATE);
        cpu.charge(70 + 84 + 56 + 112 + 112);
    }
    cpu.rts()
}
